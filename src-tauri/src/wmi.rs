//! COM and every WMI object stay on the dedicated monitor thread.
use crate::monitor_identity::instance_key;
use std::{marker::PhantomData, rc::Rc};
use windows::{
    core::{w, BSTR, PCWSTR},
    Win32::{
        Foundation::RPC_E_TOO_LATE,
        System::{Com::*, Variant::VARIANT, Wmi::*},
    },
};

pub struct ComApartment {
    _thread_bound: PhantomData<Rc<()>>,
}
impl ComApartment {
    pub fn enter() -> Result<Self, String> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }.map_err(|e| e.to_string())?;
        let apartment = Self {
            _thread_bound: PhantomData,
        };
        let security = unsafe {
            CoInitializeSecurity(
                None,
                -1,
                None,
                None,
                RPC_C_AUTHN_LEVEL_DEFAULT,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
                None,
            )
        };
        if let Err(error) = security {
            if error.code() != RPC_E_TOO_LATE {
                return Err(format!("Không khởi tạo được bảo mật WMI: {error}"));
            }
        }
        Ok(apartment)
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

pub struct WmiPanel {
    service: IWbemServices,
    method_path: BSTR,
    brightness_path: BSTR,
    input: IWbemClassObject,
    pub key: String,
    pub initial: u32,
}

fn property(object: &IWbemClassObject, name: PCWSTR) -> Result<VARIANT, String> {
    let mut value = VARIANT::default();
    unsafe { object.Get(name, 0, &mut value, None, None) }.map_err(|e| e.to_string())?;
    Ok(value)
}
fn text(object: &IWbemClassObject, name: PCWSTR) -> Result<BSTR, String> {
    BSTR::try_from(&property(object, name)?).map_err(|e| e.to_string())
}
fn number(object: &IWbemClassObject, name: PCWSTR) -> Result<u32, String> {
    u32::try_from(&property(object, name)?).map_err(|e| e.to_string())
}

fn query(service: &IWbemServices, wql: &str) -> Result<Vec<IWbemClassObject>, String> {
    let enumerator = unsafe {
        service.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(wql),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )
    }
    .map_err(|e| e.to_string())?;
    let mut objects = Vec::new();
    for _ in 0..64 {
        let mut batch = [None];
        let mut count = 0;
        let status = unsafe { enumerator.Next(1500, &mut batch, &mut count) };
        status.ok().map_err(|e| e.to_string())?;
        if count == 0 {
            if status.0 == WBEM_S_TIMEDOUT.0 {
                return Err("WMI phản hồi quá chậm khi liệt kê màn hình".into());
            }
            return Ok(objects);
        }
        if let Some(object) = batch[0].take() {
            objects.push(object);
        }
    }
    Err("WMI trả về quá nhiều màn hình".into())
}

pub fn panels() -> Result<Vec<WmiPanel>, String> {
    let service = unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| e.to_string())?;
        let empty = BSTR::new();
        let service = locator
            .ConnectServer(
                &BSTR::from("ROOT\\WMI"),
                &empty,
                &empty,
                &empty,
                WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
                &empty,
                None,
            )
            .map_err(|e| e.to_string())?;
        CoSetProxyBlanket(
            &service,
            10,
            0,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .map_err(|e| e.to_string())?;
        service
    };
    let brightness = query(&service, "SELECT InstanceName, CurrentBrightness, __PATH FROM WmiMonitorBrightness WHERE Active=TRUE")?;
    if brightness.is_empty() {
        return Ok(Vec::new());
    }
    let methods = query(
        &service,
        "SELECT InstanceName, __PATH FROM WmiMonitorBrightnessMethods WHERE Active=TRUE",
    )?;
    let mut method_class = None;
    unsafe {
        service.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            Some(&mut method_class),
            None,
        )
    }
    .map_err(|e| e.to_string())?;
    let method_class = method_class.ok_or("WMI thiếu lớp điều chỉnh độ sáng")?;
    let mut signature = None;
    unsafe {
        method_class.GetMethod(
            w!("WmiSetBrightness"),
            0,
            &mut signature,
            std::ptr::null_mut(),
        )
    }
    .map_err(|e| e.to_string())?;
    let signature = signature.ok_or("WMI thiếu phương thức WmiSetBrightness")?;
    let mut result = Vec::new();
    for object in brightness {
        let instance = text(&object, w!("InstanceName"))?.to_string();
        let key = instance_key(&instance);
        let method = methods.iter().find(|method| {
            text(method, w!("InstanceName"))
                .is_ok_and(|name| name.to_string().eq_ignore_ascii_case(&instance))
        });
        let Some(method) = method else {
            continue;
        };
        let initial = number(&object, w!("CurrentBrightness"))?;
        if initial > 100 {
            continue;
        }
        let input = unsafe { signature.SpawnInstance(0) }.map_err(|e| e.to_string())?;
        unsafe { input.Put(w!("Timeout"), 0, &VARIANT::from(0u32), 0) }
            .map_err(|e| e.to_string())?;
        result.push(WmiPanel {
            service: service.clone(),
            method_path: text(method, w!("__PATH"))?,
            brightness_path: text(&object, w!("__PATH"))?,
            input,
            key,
            initial,
        });
    }
    Ok(result)
}

impl WmiPanel {
    pub fn read(&self) -> Result<u32, String> {
        let mut object = None;
        unsafe {
            self.service.GetObject(
                &self.brightness_path,
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                Some(&mut object),
                None,
            )
        }
        .map_err(|e| format!("Không đọc được WMI: {e}"))?;
        let value = number(
            &object.ok_or("WMI không còn thấy màn hình laptop")?,
            w!("CurrentBrightness"),
        )?;
        if value > 100 {
            return Err("WMI trả về độ sáng ngoài khoảng 0–100%".into());
        }
        Ok(value)
    }
    pub fn write(&self, value: u32) -> Result<(), String> {
        if value > 100 {
            return Err("Độ sáng phải nằm trong 0–100%".into());
        }
        unsafe {
            self.input
                .Put(w!("Brightness"), 0, &VARIANT::from(value as u8), 0)
        }
        .map_err(|e| e.to_string())?;
        let mut output = None;
        unsafe {
            self.service.ExecMethod(
                &self.method_path,
                &BSTR::from("WmiSetBrightness"),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                &self.input,
                Some(&mut output),
                None,
            )
        }
        .map_err(|e| format!("Không ghi được WMI: {e}"))?;
        // Do not treat an absent result or a nonzero provider result as success.
        let status = number(
            &output.ok_or("WMI không trả kết quả điều chỉnh")?,
            w!("ReturnValue"),
        )?;
        if status != 0 {
            return Err(format!("WMI từ chối điều chỉnh độ sáng (mã {status})"));
        }
        Ok(())
    }
}
