use anyhow::Result;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use windows::{
    core::{Owned, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
            WICConvertBitmapSource,
        },
        Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::{
            Shell::{
                AssocQueryStringW, SHGetFileInfoW, ASSOCF_INIT_IGNOREUNKNOWN,
                ASSOCSTR_FRIENDLYDOCNAME, SHFILEINFOW, SHGFI_ICON, SHGFI_USEFILEATTRIBUTES,
            },
            WindowsAndMessaging::HICON,
        },
    },
};

pub fn lookup(p: &Value) -> Result<Value> {
    let extensions: Vec<String> = serde_json::from_value(p["extensions"].clone())?;
    // The RPC worker may already have a COM apartment. Only release our own initialization.
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if init != RPC_E_CHANGED_MODE {
        init.ok()?;
    }
    let result = associations(extensions);
    if init.is_ok() {
        unsafe { CoUninitialize() };
    }
    result
}

fn associations(extensions: Vec<String>) -> Result<Value> {
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    let mut types = serde_json::Map::new();
    for ext in extensions {
        if ext.contains(['.', '/', '\\', ':', '\0']) {
            continue;
        }
        // Query a synthetic name without opening a real file or invoking a thumbnail provider.
        let file = if ext.is_empty() {
            HSTRING::from("file")
        } else {
            HSTRING::from(format!("file.{ext}"))
        };
        let mut info = SHFILEINFOW::default();
        let found = unsafe {
            SHGetFileInfoW(
                &file,
                FILE_ATTRIBUTE_NORMAL,
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_USEFILEATTRIBUTES | SHGFI_ICON,
            )
        };
        let image = if found != 0 {
            let icon = unsafe { Owned::new(info.hIcon) };
            icon_url(&factory, *icon).unwrap_or_default()
        } else {
            String::new()
        };
        let name = document_name(&ext);
        types.insert(ext, json!({"name":name,"icon":image}));
    }
    Ok(Value::Object(types))
}

// Only cache registered names. For unknown types the UI uses each filename's original case.
fn document_name(ext: &str) -> String {
    if ext.is_empty() {
        return String::new();
    }
    let mut label = [0u16; 260];
    let mut len = label.len() as u32;
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            ASSOCSTR_FRIENDLYDOCNAME,
            &HSTRING::from(format!(".{ext}")),
            PCWSTR::null(),
            Some(PWSTR(label.as_mut_ptr())),
            &mut len,
        )
    };
    if result.is_err() {
        return String::new();
    }
    String::from_utf16_lossy(label.split(|c| *c == 0).next().unwrap_or_default())
}

fn icon_url(factory: &IWICImagingFactory, icon: HICON) -> Result<String> {
    let mut width = 0;
    let mut height = 0;
    let pixels = unsafe {
        let bitmap = factory.CreateBitmapFromHICON(icon)?;
        let source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &bitmap)?;
        source.GetSize(&mut width, &mut height)?;
        let mut data = vec![0; (width * height * 4) as usize];
        source.CopyPixels(std::ptr::null(), width * 4, &mut data)?;
        data
    };
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}
