//! Eventos de progreso de Boddy. No transmite contenido al monitor.
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Flujo<'a> {
    root: &'a Path,
    sesion: String,
    activo: bool,
    termino: bool,
}
impl<'a> Flujo<'a> {
    pub fn iniciar(root: &'a Path, request: &Value) -> Self {
        let activo =
            request["use_knowledge"] == true && std::env::var_os("BODDY_SIN_FLUJO").is_none();
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let s = Self {
            root,
            sesion: format!("{}-{n}", std::process::id()),
            activo,
            termino: false,
        };
        s.emitir("inicio", 0, 0, 0, 0, 0);
        s
    }
    fn emitir(
        &self,
        fase: &str,
        fuentes: usize,
        revisar: usize,
        hipotesis: usize,
        entrada: u64,
        salida: u64,
    ) {
        if self.activo {
            let payload = json!({"sesion":self.sesion,"fase":fase,"fuentes":fuentes.min(16),
                "revisar":revisar.min(16),"hipotesis":hipotesis.min(16),"entrada":entrada.min(65536),"salida":salida.min(8192)});
            // Un visor ausente o bloqueado no debe romper el chat.
            let _ = boddy_supergrafo::pulse(self.root, &payload);
        }
    }
    pub fn evidencias(&self, m: &Value) {
        let n = |p: &str| m[p].as_array().map_or(0, Vec::len);
        self.emitir(
            "evidencia",
            n("fuentes"),
            n("revisar"),
            n("hipotesis_excluidas"),
            0,
            0,
        );
    }
    pub fn modelo(&self) {
        self.emitir("qwen", 0, 0, 0, 0, 0);
    }
    pub fn finalizado(&mut self, res: &Value) {
        let fase = if res["finish_reason"] == "no_library_match" {
            "abstencion"
        } else {
            "respuesta"
        };
        self.emitir(
            fase,
            0,
            0,
            0,
            res["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            res["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        );
        self.termino = true;
    }
}
impl Drop for Flujo<'_> {
    fn drop(&mut self) {
        if !self.termino {
            self.emitir("error", 0, 0, 0, 0, 0);
        }
    }
}
