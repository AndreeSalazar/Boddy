use windows::{
    Win32::{
        Media::Speech::{ISpeechVoice, SVSFIsNotXML, SpVoice},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
    },
    core::BSTR,
};

/// Uses only the installed Windows speech engine. No device recording, network or XML.
pub fn say(text: &str) -> Result<String, String> {
    let text = text.chars().take(400).collect::<String>();
    if text.trim().is_empty() {
        return Err("No hay texto para leer.".into());
    }
    // SAFETY: COM is initialized and released on this same background thread.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| format!("Voz: {e}"))?;
        struct Com;
        impl Drop for Com {
            fn drop(&mut self) {
                unsafe { CoUninitialize() }
            }
        }
        let _com = Com;
        let voice: ISpeechVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("Voz: {e}"))?;
        let tokens = voice
            .GetVoices(&BSTR::new(), &BSTR::new())
            .map_err(|e| format!("Voz: {e}"))?;
        let mut spanish = false;
        for i in 0..tokens.Count().unwrap_or(0).clamp(0, 64) {
            if let Ok(token) = tokens.Item(i) {
                let lang = token
                    .GetAttribute(&BSTR::from("Language"))
                    .unwrap_or_default()
                    .to_string();
                if lang
                    .split(';')
                    .filter_map(|s| u32::from_str_radix(s.trim(), 16).ok())
                    .any(|lcid| lcid & 0x3ff == 0x0a)
                    && voice.putref_Voice(&token).is_ok()
                {
                    spanish = true;
                    break;
                }
            }
        }
        voice
            .Speak(&BSTR::from(text), SVSFIsNotXML)
            .map_err(|e| format!("Voz: {e}"))?;
        Ok(if spanish {
            "Voz española local"
        } else {
            "Voz predeterminada de Windows"
        }
        .into())
    }
}
