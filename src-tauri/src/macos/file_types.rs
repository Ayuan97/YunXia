use anyhow::{Context, Result};
use objc2::{rc::autoreleasepool, AnyThread};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage, NSWorkspace};
use objc2_foundation::{NSDataBase64EncodingOptions, NSDictionary, NSPoint, NSRect, NSSize, NSString};
use objc2_uniform_type_identifiers::{UTType, UTTypeData};
use serde_json::{json, Value};

pub fn lookup(p: &Value) -> Result<Value> {
    let extensions: Vec<String> = serde_json::from_value(p["extensions"].clone())?;
    // The RPC worker does not have the main event loop's autorelease pool.
    autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let mut types = serde_json::Map::new();
        for ext in extensions {
            if ext.contains(['.', '/', '\\', ':', '\0']) {
                continue;
            }
            let kind = UTType::typeWithFilenameExtension(&NSString::from_str(&ext));
            let name = kind.as_ref()
                .filter(|t| t.isDeclared() && !ext.is_empty())
                .and_then(|t| t.localizedDescription())
                .map(|label| label.to_string());
            // UTTypeData is Apple's constant for a generic file without an extension.
            let kind = kind.as_deref().unwrap_or_else(|| unsafe { UTTypeData });
            let icon = icon_url(&workspace.iconForContentType(kind))?;
            types.insert(ext, json!({"name": name.unwrap_or_default(), "icon": icon}));
        }
        Ok(Value::Object(types))
    })
}

fn icon_url(image: &NSImage) -> Result<String> {
    let mut rect = NSRect::new(NSPoint::new(0., 0.), NSSize::new(64., 64.));
    // AppKit receives a writable rect and no custom rendering hints or PNG properties.
    let cg = unsafe { image.CGImageForProposedRect_context_hints(&mut rect, None, None) }
        .context("无法读取系统文件图标")?;
    let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg);
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }.context("无法编码文件图标")?;
    let data = png.base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty());
    Ok(format!("data:image/png;base64,{data}"))
}
