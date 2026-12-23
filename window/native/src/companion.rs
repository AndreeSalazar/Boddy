use crate::{
    host::{Services, append_log},
    voice,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    base::Disableable,
    component::{
        button::{Button, ButtonVariants},
        input::{Input, InputEvent, InputState},
        theme::{Theme, ThemeMode},
    },
    *,
};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
    core::PWSTR,
};

const BG: u32 = 0x11121a;
const PANEL: u32 = 0x1a1b29;
const LINE: u32 = 0x35334a;
const VIOLET: u32 = 0xb5a8ff;
const MINT: u32 = 0x85d9c3;
const INK: u32 = 0xf5f2ff;
const MUTED: u32 = 0xa3a7bd;
const GREETING: &str = "Hola, Eddi. Soy Boddy. Estoy aquí para acompañarte.";
const REFRESH: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default)]
struct Presence {
    alive: bool,
    paused: bool,
    state: String,
    detail: String,
}

fn image_matches(pid: u32, expected: &Path) -> bool {
    // SAFETY: valid process handle, fixed buffer, length checked, no mutation of process.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut buffer = [0u16; 32768];
        let mut len = buffer.len() as u32;
        let result =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        if result.is_err() || len as usize > buffer.len() {
            return false;
        }
        let got = PathBuf::from(String::from_utf16_lossy(&buffer[..len as usize]));
        got.canonicalize()
            .ok()
            .zip(expected.canonicalize().ok())
            .is_some_and(|(a, b)| {
                a.to_string_lossy()
                    .eq_ignore_ascii_case(&b.to_string_lossy())
            })
    }
}

fn presence(services: &Services) -> Presence {
    let Ok(v) = services.call("resident-status", &json!({})) else {
        return Presence {
            state: "No disponible".into(),
            detail: "No pude consultar el Resident.".into(),
            ..Default::default()
        };
    };
    let alive = v["lock"]["pid"]
        .as_u64()
        .and_then(|pid| u32::try_from(pid).ok())
        .is_some_and(|pid| image_matches(pid, &services.cli));
    let paused = v["paused"] == true;
    let event = &v["last_event"];
    let raw = event["state"].as_str().unwrap_or("");
    let result = &event["result"];
    let state = if !alive {
        "Desconectado"
    } else if paused {
        "En pausa"
    } else {
        match raw {
            "training_cuda" => "Entrenando CUDA",
            "trained_cuda" => "Aprendizaje registrado",
            "self_correction" => "Corrigiendo errores",
            "web_study" | "web_checked" => "Escuela web",
            "pc_study" => "Estudiando código local",
            "deferred" => "Cuidando recursos",
            "error" => "Revisar aprendizaje",
            _ => "Resident activo",
        }
    };
    let detail = if !alive {
        "El Resident no está ejecutándose.".into()
    } else if paused {
        "El estudio está pausado.".into()
    } else {
        match raw {
            "trained_cuda" => format!(
                "Generación {}/{} · selección {}/{}",
                result["natural_exam"]["passed"],
                result["natural_exam"]["total"],
                result["natural_exam"]["selection_passed"],
                result["natural_exam"]["total"]
            ),
            "self_correction" => format!(
                "Ronda {} · {} errores a corregir",
                result["round"], result["corrected"]
            ),
            "pc_study" => format!(
                "{} · {} fuentes revisadas",
                result["project"].as_str().unwrap_or("Proyecto"),
                result["reviewed"]
            ),
            "deferred" => "Esperando CPU/GPU libre para no molestarte.".into(),
            "error" => "Último ciclo no completado. Consulta Studio.".into(),
            _ => "Rust y Python · aprendizaje local".into(),
        }
    };
    Presence {
        alive,
        paused,
        state: state.into(),
        detail,
    }
}

fn bounds(cx: &App, w: f32, h: f32, offset: f32) -> Bounds<Pixels> {
    if let Some(display) = cx.primary_display() {
        let visible = display.visible_bounds();
        Bounds {
            origin: point(
                (visible.origin.x + visible.size.width - px(w + 18.)).max(visible.origin.x),
                (visible.origin.y + visible.size.height - px(h + offset)).max(visible.origin.y),
            ),
            size: size(px(w), px(h)),
        }
    } else {
        Bounds::centered(None, size(px(w), px(h)), cx)
    }
}
fn mascot() -> Div {
    div()
        .size(px(48.))
        .rounded(px(16.))
        .bg(rgb(VIOLET))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .child(
            div()
                .flex()
                .gap_2()
                .child(div().size(px(6.)).rounded_full().bg(rgb(BG)))
                .child(div().size(px(6.)).rounded_full().bg(rgb(BG))),
        )
        .child(div().w(px(15.)).h(px(4.)).rounded_full().bg(rgb(BG)))
}

struct Icon {
    services: Services,
    current: Presence,
    panel: Option<AnyWindowHandle>,
    opening: bool,
}
impl Icon {
    fn new(cx: &mut Context<Self>) -> Self {
        let services = Services::discover();
        let copy = services.clone();
        cx.spawn(async move |weak, cx| {
            loop {
                let s = copy.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { presence(&s) })
                    .await;
                if weak
                    .update(cx, |this, cx| {
                        this.current = result;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(REFRESH).await;
            }
        })
        .detach();
        let task = cx
            .background_executor()
            .spawn(async move { voice::say(GREETING) });
        cx.spawn(async move |_, _| {
            append_log(if task.await.is_ok() {
                "companion greeting spoken"
            } else {
                "companion greeting voice unavailable"
            });
        })
        .detach();
        Self {
            services,
            current: Presence {
                state: "Iniciando".into(),
                ..Default::default()
            },
            panel: None,
            opening: false,
        }
    }
    fn open(&mut self, cx: &mut Context<Self>) {
        if self.panel.is_some_and(|p| {
            p.update(cx, |_, window, _| window.activate_window())
                .is_ok()
        }) {
            return;
        }
        if self.opening {
            return;
        }
        self.opening = true;
        let services = self.services.clone();
        let initial = self.current.clone();
        let task = open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds(cx, 390., 445., 110.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Boddy · compañero".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(355.), px(400.))),
                kind: WindowKind::Normal,
                ..Default::default()
            },
            cx,
            move |window, cx| cx.new(|cx| Panel::new(services, initial, window, cx)),
        );
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |this, cx| {
                this.opening = false;
                this.panel = result.ok().map(|(handle, _)| handle);
                cx.notify();
            });
        })
        .detach();
    }
}
impl Render for Icon {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(BG))
            .border_1()
            .border_color(rgb(LINE))
            .rounded(px(14.))
            .p_2()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("open-companion")
                    .cursor_pointer()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(mascot())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_color(rgb(INK))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Boddy"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(div().size(px(7.)).rounded_full().bg(rgb(
                                        if self.current.alive && !self.current.paused {
                                            MINT
                                        } else {
                                            MUTED
                                        },
                                    )))
                                    .child(div().text_xs().text_color(rgb(MUTED)).child(
                                        if self.current.alive {
                                            "Residente"
                                        } else {
                                            "Sin conexión"
                                        },
                                    )),
                            ),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.open(cx))),
            )
            .child(
                div()
                    .id("close-icon")
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("×")
                    .on_click(cx.listener(|_, _, window, _| window.remove_window())),
            )
    }
}

fn action_label(a: &str) -> Option<&'static str> {
    Some(match a {
        "resident_status" => "Consultar estudio",
        "resources" => "Ver recursos GPU",
        "source_list" => "Listar código local",
        "open_project" => "Abrir carpeta Boddy",
        "open_graph" => "Abrir SUPER GRAFO",
        _ => return None,
    })
}
struct Panel {
    services: Services,
    current: Presence,
    input: Entity<InputState>,
    answer: String,
    busy: bool,
    speaking: bool,
    notice: String,
    pending_pc: Option<(String, String, String)>,
    _sub: Subscription,
}
impl Panel {
    fn new(
        services: Services,
        initial: Presence,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Pregúntame algo…"));
        let sub = cx.subscribe_in(&input, window, |this, _, e, w, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                this.send(w, cx)
            }
        });
        let copy = services.clone();
        cx.spawn(async move |weak, cx| {
            loop {
                let s = copy.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { presence(&s) })
                    .await;
                if weak
                    .update(cx, |this, cx| {
                        this.current = result;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(REFRESH).await;
            }
        })
        .detach();
        Self {
            services,
            current: initial,
            input,
            answer: GREETING.into(),
            busy: false,
            speaking: false,
            notice: "Modo local · escribe pc + una orden".into(),
            pending_pc: None,
            _sub: sub,
        }
    }
    fn send(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let q = self.input.read(cx).value().trim().to_string();
        if q.is_empty() || self.busy {
            return;
        }
        self.input.update(cx, |s, cx| s.set_value("", w, cx));
        self.pending_pc = None;
        let lower = q.to_lowercase();
        if lower.starts_with("pc ") {
            self.request_pc(q, None, cx);
            return;
        }
        if ["hola", "hola boddy", "buenos dias", "buenos días"].contains(&lower.as_str()) {
            self.answer = GREETING.into();
            cx.notify();
            return;
        }
        if lower.contains("estudiando")
            || lower.contains("qué haces")
            || lower.contains("que haces")
        {
            self.answer = format!("{}: {}", self.current.state, self.current.detail);
            cx.notify();
            return;
        }
        self.busy = true;
        cx.notify();
        let services = self.services.clone();
        let task = cx
            .background_executor()
            .spawn(async move { services.call("decision", &json!({"pregunta":q})) });
        cx.spawn(async move |weak, cx| {
            let reply = task.await;
            let _ = weak.update(cx, |this, cx| {
                this.busy = false;
                this.answer = match reply {
                    Ok(v) => v["content"]
                        .as_str()
                        .unwrap_or("No encontré evidencia suficiente.")
                        .chars()
                        .take(1800)
                        .collect(),
                    Err(e) => e,
                };
                cx.notify();
            });
        })
        .detach();
    }
    fn request_pc(
        &mut self,
        q: String,
        approval: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        cx.notify();
        let s = self.services.clone();
        let question = q.clone();
        let task = cx.background_executor().spawn(async move {
            let payload = match approval {
                Some((model, action)) => {
                    json!({"question":question,"model":model,"confirmed":action})
                }
                None => json!({"question":question}),
            };
            s.call("cerebro-pc", &payload)
        });
        cx.spawn(async move|weak,cx|{
            let result=task.await;
            let _=weak.update(cx,|this,cx|{
                this.busy=false;
                this.pending_pc=None;
                this.answer=match result{
                    Ok(v) if v["status"]=="confirmation_required"=>{
                        let action=v["action"].as_str().unwrap_or("").to_owned();
                        let model=v["model"].as_str().unwrap_or("").to_owned();
                        if let Some(label)=action_label(&action){
                            this.pending_pc=Some((q,model,action));
                            format!("Propuesta: {label}.\n{}\nNo he ejecutado nada; confirma si es lo que quieres.",v["plan"]["description"].as_str().or_else(||v["plan"]["program"].as_str()).unwrap_or(""))
                        }else{"No reconozco esa acción.".into()}
                    }
                    Ok(v) if v["status"]=="completed"=>{
                        format!("{}: completado.\n{}",action_label(v["action"].as_str().unwrap_or("")).unwrap_or("PC"),
                            serde_json::to_string_pretty(&v["result"]).unwrap_or_default().chars().take(1600).collect::<String>())
                    }
                    Ok(_)=>"No puedo realizar esa orden con el catálogo local permitido.".into(),
                    Err(e)=>e,
                };
                cx.notify();
            });
        }).detach();
    }
    fn confirm_pc(&mut self, cx: &mut Context<Self>) {
        if !self.busy {
            if let Some((q, id, action)) = self.pending_pc.take() {
                self.request_pc(q, Some((id, action)), cx);
            }
        }
    }
    fn speak(&mut self, cx: &mut Context<Self>) {
        if self.speaking {
            return;
        }
        self.speaking = true;
        cx.notify();
        let text = self.answer.clone();
        let task = cx
            .background_executor()
            .spawn(async move { voice::say(&text) });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |this, cx| {
                this.speaking = false;
                this.notice = result.unwrap_or_else(|e| e);
                cx.notify();
            });
        })
        .detach();
    }
    fn toggle(&mut self, cx: &mut Context<Self>) {
        if !self.current.alive || self.busy {
            return;
        }
        let mode = if self.current.paused {
            "resident-resume"
        } else {
            "resident-pause"
        };
        self.busy = true;
        cx.notify();
        let service = self.services.clone();
        let task = cx.background_executor().spawn(async move {
            service.call(mode, &json!({}))?;
            Ok::<_, String>(presence(&service))
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(p) => this.current = p,
                    Err(e) => this.notice = e,
                };
                cx.notify();
            });
        })
        .detach();
    }
}
impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div().flex().items_center().gap_3().child(mascot()).child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(20.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Boddy"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child("Compañero personal"),
                        ),
                ),
            )
            .child(
                div()
                    .bg(rgb(PANEL))
                    .rounded(px(12.))
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_color(rgb(if self.current.alive && !self.current.paused {
                                MINT
                            } else {
                                MUTED
                            }))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.current.state.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(MUTED))
                            .child(self.current.detail.clone()),
                    ),
            )
            .child(
                div()
                    .id("answer-scroll")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .p_3()
                    .rounded(px(12.))
                    .bg(rgb(PANEL))
                    .child(self.answer.clone()),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&self.input)))
                    .child(
                        Button::new("send")
                            .primary()
                            .label("Enviar")
                            .disabled(self.busy)
                            .on_click(cx.listener(|this, _, w, cx| this.send(w, cx))),
                    ),
            )
            .when(self.pending_pc.is_some(), |v| {
                v.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("approve-pc")
                                .primary()
                                .label("Confirmar acción")
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, _, cx| this.confirm_pc(cx))),
                        )
                        .child(
                            Button::new("cancel-pc")
                                .outline()
                                .label("Cancelar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pending_pc = None;
                                    this.answer = "Acción cancelada.".into();
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("speak")
                            .outline()
                            .label(if self.speaking {
                                "Leyendo…"
                            } else {
                                "Escuchar"
                            })
                            .disabled(self.speaking)
                            .on_click(cx.listener(|this, _, _, cx| this.speak(cx))),
                    )
                    .child(
                        Button::new("pause")
                            .outline()
                            .label(if self.current.paused {
                                "Reanudar"
                            } else {
                                "Pausar"
                            })
                            .disabled(!self.current.alive || self.busy)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle(cx))),
                    )
                    .child(
                        Button::new("studio")
                            .outline()
                            .label("Studio")
                            .on_click(cx.listener(|this, _, _, cx| {
                                match std::env::current_exe().and_then(|exe| {
                                    std::process::Command::new(exe)
                                        .current_dir(&this.services.root)
                                        .spawn()
                                }) {
                                    Ok(_) => {}
                                    Err(e) => {
                                        this.notice = e.to_string();
                                        cx.notify();
                                    }
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(self.notice.clone()),
            )
    }
}
pub fn launch() {
    application().with_assets(assets::Assets).run(|cx| {
        init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds(cx, 178., 76., 18.))),
                titlebar: None,
                kind: WindowKind::PopUp,
                is_resizable: false,
                is_minimizable: false,
                focus: false,
                ..Default::default()
            },
            cx,
            |_, cx| cx.new(Icon::new),
        )
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::image_matches;
    use std::path::Path;
    #[test]
    fn wrong_process_path_is_not_resident() {
        assert!(!image_matches(
            std::process::id(),
            Path::new("not-real.exe")
        ));
    }
}
