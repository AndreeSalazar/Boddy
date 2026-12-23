mod chat_view;
use crate::host::{Services, append_log};
use gpui_kit::{base::Disableable, prelude::FluentBuilder};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        theme::{Theme, ThemeMode},
    },
    *,
};
use serde_json::json;

const BG: u32 = 0x151517;
const RAIL: u32 = 0x1a1a1e;
const PANEL: u32 = 0x202025;
const RAISED: u32 = 0x2a2931;
const LINE: u32 = 0x34343d;
const INK: u32 = 0xf4f3f6;
const MUTED: u32 = 0xa9a8b3;
const VIOLET: u32 = 0xb9a9ff;
const SOFT: u32 = 0x302942;
const MINT: u32 = 0x8edac3;
const AMBER: u32 = 0xf1c88c;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Chat,
    Web,
    Teacher,
    System,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Local,
    Creative,
    Qwen,
    Cpu,
}
#[derive(Clone)]
struct Citation {
    label: String,
    text: String,
    url: String,
}
struct Studio {
    services: Services,
    graph: bool,
    cli: bool,
    engine_ready: bool,
    page: Page,
    mode: Mode,
    pending: bool,
    messages: Vec<(bool, String, Mode)>,
    pending_pc: Option<(String, String, String)>,
    web_question: String,
    web_citations: Vec<Citation>,
    web_state: Option<bool>,
    error: Option<String>,
    notice: Option<String>,
    chat_input: Entity<TextareaState>,
    web_input: Entity<InputState>,
    teacher_input: Entity<TextareaState>,
    teacher_key_input: Entity<InputState>,
    teacher_key: Option<String>,
    teacher_lesson: Option<String>,
    teacher_cut: bool,
    scroll: ScrollHandle,
    _input_events: Vec<Subscription>,
}
impl Studio {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chat_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Escribe una pregunta o una idea…")
                .auto_grow(2, 6)
                .submit_on_enter(true)
        });
        let web_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Pregunta sobre Rust o Cargo…"));
        let teacher_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Ej.: ¿Cómo enseño manejo de errores con Result en Rust?")
                .auto_grow(2, 6)
        });
        let events = vec![
            cx.subscribe_in(&chat_input, window, |this, _, e, w, cx| {
                if let InputEvent::PressEnter { shift: false, .. } = e {
                    this.send_chat(w, cx);
                }
            }),
            cx.subscribe_in(&web_input, window, |this, _, e, w, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.send_web(w, cx);
                }
            }),
        ];
        let services = Services::discover();
        let cli = services.cli.is_file();
        let graph = services.graph_present();
        Self {
            services,
            cli,
            graph,
            engine_ready: false,
            page: Page::Chat,
            mode: Mode::Local,
            pending: false,
            messages: Vec::new(),
            pending_pc: None,
            web_question: String::new(),
            web_citations: Vec::new(),
            web_state: None,
            error: None,
            notice: None,
            chat_input,
            web_input,
            teacher_input,
            teacher_key_input: Self::new_teacher_key_input(window, cx),
            teacher_key: None,
            teacher_lesson: None,
            teacher_cut: false,
            scroll: ScrollHandle::new(),
            _input_events: events,
        }
    }

    fn select(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.pending_pc = None;
        self.error = None;
        self.notice = None;
        cx.notify();
    }
    fn send_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.chat_input.read(cx).value().trim().to_string();
        if self.pending || q.is_empty() {
            return;
        }
        if !self.cli || (self.mode == Mode::Cpu && !self.graph) {
            self.error = Some("Comprueba las dependencias en Ajustes.".into());
            cx.notify();
            return;
        }
        self.chat_input
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.pending_pc = None;
        self.ask(q, cx);
    }
    fn send_web(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.web_input.read(cx).value().trim().to_string();
        if self.pending || q.is_empty() {
            return;
        }
        if q.len() > 240 {
            self.error = Some("La pregunta admite hasta 240 bytes.".into());
            cx.notify();
            return;
        }
        if !self.graph || !self.cli {
            self.error = Some("Escuela web requiere Boddy CLI y SUPER GRAFO.".into());
            cx.notify();
            return;
        }
        self.web_input
            .update(cx, |i, cx| i.set_value("", window, cx));
        self.query_web(q, cx);
    }
    fn query_web(&mut self, q: String, cx: &mut Context<Self>) {
        self.page = Page::Web;
        self.pending = true;
        self.error = None;
        self.notice = None;
        self.web_question = q.clone();
        self.web_state = None;
        self.web_citations.clear();
        cx.notify();
        let services = self.services.clone();
        let task = cx.background_executor().spawn(async move {
            services.call(
                "web-rust",
                &json!({"action":"consultar","pregunta":q,"modo":"bilingue"}),
            )
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |this, cx| {
                this.pending = false;
                match result {
                    Ok(v) => {
                        this.web_citations = v["citas"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|c| {
                                Some(Citation {
                                    label: format!(
                                        "{} · revisión {} · bloque {}",
                                        c["fuente"].as_str()?,
                                        c["revision"],
                                        c["bloque"]
                                    ),
                                    text: c["cita"].as_str()?.into(),
                                    url: c["url"].as_str()?.into(),
                                })
                            })
                            .collect();
                        let found =
                            v["estado"] == "citas_encontradas" && !this.web_citations.is_empty();
                        this.web_state = Some(found);
                        append_log(if found { "web evidence" } else { "web abstain" });
                    }
                    Err(e) => {
                        this.error = Some(e);
                        append_log("web error");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn engine(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        self.pending = true;
        self.error = None;
        self.notice = Some("Cargando Qwen local…".into());
        cx.notify();
        let services = self.services.clone();
        let task = cx
            .background_executor()
            .spawn(async move { services.start_engine() });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |this, cx| {
                this.pending = false;
                match result {
                    Ok(()) => {
                        this.engine_ready = true;
                        this.notice = Some("Motor local listo.".into());
                    }
                    Err(e) => {
                        this.notice = None;
                        this.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn navigation(
        &self,
        p: Page,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.page == p;
        div()
            .id(id)
            .cursor_pointer()
            .px_3()
            .py_2()
            .rounded(px(9.))
            .w_full()
            .text_color(rgb(if active { INK } else { MUTED }))
            .bg(rgb(if active { SOFT } else { RAIL }))
            .hover(|b| b.bg(rgb(RAISED)))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| this.select(p, cx)))
    }
    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .w(px(204.))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(RAIL))
            .border_r_1()
            .border_color(rgb(LINE))
            .px_4()
            .pt_4()
            .pb_4()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_2()
                    .pb_6()
                    .child(
                        div()
                            .size(px(38.))
                            .rounded(px(12.))
                            .bg(rgb(VIOLET))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(BG))
                            .font_weight(FontWeight::BOLD)
                            .child("B"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Boddy"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("ASISTENTE PERSONAL"),
                            ),
                    ),
            )
            .child(
                div()
                    .px_2()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("TU ESPACIO"),
            )
            .child(self.navigation(Page::Chat, "nav-chat", "Chat", cx))
            .child(self.navigation(Page::Web, "nav-web", "Escuela web", cx))
            .child(self.navigation(Page::Teacher, "nav-teacher", "Profesor", cx))
            .child(self.navigation(Page::System, "nav-system", "Ajustes", cx))
            .child(div().flex_1())
            .child(
                div()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(PANEL))
                    .p_3()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child("MEMORIA LOCAL"),
                    )
                    .child(div().pt_1().text_sm().child("SUPER GRAFO"))
                    .child(
                        div()
                            .text_xs()
                            .pt_1()
                            .text_color(rgb(if self.graph { MINT } else { AMBER }))
                            .child(if self.graph {
                                "● Detectado"
                            } else {
                                "○ No encontrado"
                            }),
                    ),
            )
    }
    fn school(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cards = self.web_citations.iter().enumerate().map(|(i, c)| {
            let url = c.url.clone();
            div()
                .p_4()
                .rounded(px(12.))
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(LINE))
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_xs().text_color(rgb(MINT)).child(c.label.clone()))
                .child(div().child(c.text.clone()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new(("copiar", i))
                                .ghost()
                                .label("Copiar fuente")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                                    this.notice = Some("Enlace de la fuente copiado.".into());
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .flex_1()
                                .child(c.url.clone()),
                        ),
                )
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px_7()
            .pb_5()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .pb_3()
                    .items_center()
                    .child(
                        div().flex_1().child(
                            Input::new(&self.web_input).disabled(self.pending || !self.graph),
                        ),
                    )
                    .child(
                        Button::new("web-find")
                            .primary()
                            .label("Buscar evidencia")
                            .disabled(self.pending || !self.graph)
                            .on_click(cx.listener(|this, _, w, cx| this.send_web(w, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .pb_5()
                    .child(
                        Button::new("web-ex")
                            .outline()
                            .label("Ejemplo con cita")
                            .disabled(!self.graph || self.pending)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.query_web(
                                    "¿Cómo compilo las pruebas sin ejecutarlas?".into(),
                                    cx,
                                )
                            })),
                    )
                    .child(
                        Button::new("web-no")
                            .ghost()
                            .label("Ejemplo sin evidencia")
                            .disabled(!self.graph || self.pending)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.query_web(
                                    "¿Cuánta VRAM usa cargo test en mi RTX 3060?".into(),
                                    cx,
                                )
                            })),
                    ),
            )
            .child(
                div()
                    .id("web-scroll")
                    .overflow_y_scroll()
                    .min_h_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .when(!self.web_question.is_empty(), |v| {
                        v.child(div().text_lg().child(self.web_question.clone()))
                    })
                    .when(self.pending, |v| {
                        v.child(
                            div()
                                .text_color(rgb(MUTED))
                                .child("Consultando las capturas locales…"),
                        )
                    })
                    .when(!self.graph, |v| {
                        v.child(
                            div()
                                .text_color(rgb(AMBER))
                                .child("Escuela web necesita SUPER GRAFO. Revisa Ajustes."),
                        )
                    })
                    .when(self.web_state == Some(false), |v| {
                        v.child(
                            div()
                                .rounded(px(12.))
                                .p_4()
                                .bg(rgb(PANEL))
                                .border_1()
                                .border_color(rgb(LINE))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(AMBER))
                                        .child("Sin evidencia suficiente"),
                                )
                                .child(
                                    div()
                                        .pt_2()
                                        .text_color(rgb(MUTED))
                                        .child("Las páginas guardadas no respaldan una respuesta."),
                                ),
                        )
                    })
                    .when(self.web_state == Some(true), |v| {
                        v.child(div().text_sm().text_color(rgb(MINT)).child(format!(
                            "Evidencia encontrada · {} cita(s)",
                            self.web_citations.len()
                        )))
                    })
                    .children(cards),
            )
    }
    fn new_teacher_key_input(window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Pega aquí tu nueva clave NVIDIA")
        })
    }
    fn set_teacher_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.teacher_key_input.read(cx).value();
        self.teacher_key_input = Self::new_teacher_key_input(window, cx);
        let key = raw.trim();
        self.error = None;
        self.notice = None;
        if valid_session_key(key) {
            self.teacher_key = Some(key.to_owned());
            self.notice = Some("Clave aplicada a esta ventana. Aún no se ha probado con NVIDIA.".into());
        } else {
            self.error = Some("Pega solo la clave que empieza por nvapi-, sin comillas ni código.".into());
        }
        cx.notify();
    }
    fn teacher_ready(&self) -> bool {
        self.cli && (self.teacher_key.is_some()
            || std::env::var("NVIDIA_API_KEY").is_ok_and(|v| valid_session_key(&v)))
    }
    fn send_teacher(&mut self, cx: &mut Context<Self>) {
        if self.pending || !self.teacher_ready() {
            return;
        }
        let q = self.teacher_input.read(cx).value().trim().to_string();
        if q.is_empty() || q.len() > 1600 {
            self.error = Some("Escribe una pregunta pública de hasta 1600 bytes.".into());
            cx.notify();
            return;
        }
        self.pending = true;
        self.error = None;
        self.notice = None;
        self.teacher_lesson = None;
        self.teacher_cut = false;
        cx.notify();
        let services = self.services.clone();
        let key = self.teacher_key.clone();
        let task = cx.background_executor().spawn(async move {
            services.call_teacher(
                &json!({"action":"consultar","publico":true,"pregunta":q}),
                key.as_deref(),
            )
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |this, cx| {
                this.pending = false;
                match result {
                    Ok(v) => {
                        this.teacher_lesson = v["content"].as_str().map(str::to_owned);
                        this.teacher_cut = v["finish_reason"] == "length";
                        append_log("profesor borrador");
                    }
                    Err(e) => {
                        this.error = Some(e);
                        append_log("profesor error");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn teacher(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.teacher_ready();
        div().id("teacher-scroll").overflow_y_scroll().flex_1().min_h_0().px_7().pb_6().flex().flex_col().gap_4()
            .child(section("Nemotron 3 Ultra · 550B / A55B","Proveedor: NVIDIA · HTTPS · Uso externo optativo")
                .child(div().pt_2().text_sm().text_color(rgb(MUTED)).child("Envía solo la pregunta que escribas aquí. Sin historial de chat, archivos ni memoria de SUPER GRAFO."))
                .child(div().pt_3().text_sm().text_color(rgb(if ready {MINT}else{AMBER}))
                    .child(if ready {"Configuración detectada; el acceso aún debe verificarse con NVIDIA."} else {"Sin clave NVIDIA activa."})))
            .child(section("Clave NVIDIA","Solo para esta ventana. No se guarda en archivos ni en SUPER GRAFO.")
                .child(div().pt_3().flex().gap_2().items_center()
                    .child(div().flex_1().min_w_0().child(Input::new(&self.teacher_key_input)
                        .aria_label("Clave NVIDIA").disabled(self.pending)))
                    .child(Button::new("apply-teacher-key").primary().label("Usar esta clave")
                        .disabled(self.pending).on_click(cx.listener(|this,_,window,cx|this.set_teacher_key(window,cx))))
                    .when(self.teacher_key.is_some(), |row| row.child(Button::new("forget-teacher-key")
                        .outline().label("Quitar clave").disabled(self.pending).on_click(cx.listener(|this,_,window,cx|{
                            this.teacher_key = None;
                            this.teacher_key_input = Self::new_teacher_key_input(window,cx);
                            this.error = None;
                            this.notice = None;
                            cx.notify();
                        }))))))
            .child(div().rounded(px(14.)).border_1().border_color(rgb(LINE)).bg(rgb(PANEL)).p_4().flex().flex_col().gap_3()
                .child(Textarea::new(&self.teacher_input).appearance(false).disabled(!ready||self.pending))
                .child(div().flex().justify_between().items_center().gap_2()
                    .child(div().text_xs().text_color(rgb(MUTED)).child("Solo material público. El resultado es un borrador."))
                    .child(Button::new("ask-nvidia").primary().label(if self.pending{"Consultando NVIDIA…"}else{"Enviar pregunta pública a NVIDIA"})
                        .disabled(!ready||self.pending).on_click(cx.listener(|this,_,_,cx|this.send_teacher(cx))))))
            .when_some(self.teacher_lesson.clone(),|base,text|{
                let copy=text.clone();
                base.child(section("Lección propuesta · sin verificar",text)
                    .when(self.teacher_cut,|c|c.child(div().text_sm().text_color(rgb(AMBER)).child("La respuesta alcanzó el límite de salida.")))
                    .child(div().pt_3().child(Button::new("copy-teacher").outline().label("Copiar borrador")
                        .on_click(cx.listener(move|this,_,_,cx|{
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                            this.notice=Some("Borrador copiado; no se guardó en la memoria.".into());cx.notify();
                        })))))
            })
    }
    fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div().id("settings-scroll").overflow_y_scroll().flex_1().min_h_0().px_7().pb_6().flex().flex_col().gap_4()
            .child(section("Dependencias locales", format!("Boddy CLI: {} · SUPER GRAFO: {}",
                if self.cli{"encontrado"}else{"no encontrado"}, if self.graph{"detectado"}else{"no encontrado"}))
                .child(div().pt_2().text_color(rgb(MUTED)).child("La memoria y Escuela web requieren SUPER GRAFO. La app puede abrir sin él. Para una ruta distinta, configura BODDY_SG_BIN."))
                .child(div().pt_3().child(Button::new("recheck").outline().label("Comprobar dependencias")
                    .on_click(cx.listener(|this,_,_,cx|{
                        this.services.retry_dependency();this.cli=this.services.cli.is_file();this.graph=this.services.graph_present();cx.notify();
                    })))))
            .child(section("Motor de conversación","Boddy local es el motor predeterminado. Creativo (experimental), evidencia y Qwen son modos separados.")
                .child(div().pt_3().child(Button::new("engine").primary().label("Iniciar Qwen").disabled(self.pending || self.engine_ready)
                    .on_click(cx.listener(|this,_,_,cx|this.engine(cx))))))
            .child(section("Herramientas de Boddy","Laboratorio, Programar, Biblioteca y Práctica Rust siguen disponibles en la ventana anterior.")
                .child(div().pt_3().child(Button::new("old").outline().label("Abrir herramientas anteriores")
                    .on_click(cx.listener(|this,_,_,cx|{
                        if let Err(e)=this.services.open_legacy(){this.error=Some(e);cx.notify();}
                    })))))
    }
}
fn section(title: &'static str, body: impl Into<SharedString>) -> Div {
    div()
        .bg(rgb(PANEL))
        .p_4()
        .rounded(px(12.))
        .border_1()
        .border_color(rgb(LINE))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().pt_2().text_color(rgb(MUTED)).child(body.into()))
}

impl Render for Studio {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, sub) = match self.page {
            Page::Chat => (
                "Conversar",
                "Un espacio para pensar, crear y consultar tus proyectos.",
            ),
            Page::Web => (
                "Escuela web",
                "Documentación oficial, guardada en SUPER GRAFO. Sin red ni Qwen al consultar.",
            ),
            Page::Teacher => (
                "Profesor externo",
                "Pide una lección a Nemotron sin cambiar el motor local.",
            ),
            Page::System => (
                "Ajustes",
                "Controla las dependencias y qué se ejecuta en tu PC.",
            ),
        };
        let content = match self.page {
            Page::Chat => self.chat(cx).into_any_element(),
            Page::Web => self.school(cx).into_any_element(),
            Page::Teacher => self.teacher(cx).into_any_element(),
            Page::System => self.settings(cx).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .overflow_hidden()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .child(self.rail(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .when(self.page != Page::Chat, |base| base.child(
                        div()
                            .px_7()
                            .pt_6()
                            .pb_5()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(VIOLET))
                                    .child("BODDY / ESTUDIO"),
                            )
                            .child(
                                div()
                                    .text_size(px(28.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(div().text_sm().text_color(rgb(MUTED)).child(sub)),
                    ))
                    .when_some(self.error.clone(), |v, m| {
                        v.child(
                            div()
                                .mx_7()
                                .mb_3()
                                .p_3()
                                .rounded(px(8.))
                                .bg(rgb(RAISED))
                                .text_color(rgb(AMBER))
                                .child(m),
                        )
                    })
                    .when_some(self.notice.clone(), |v, m| {
                        v.child(div().mx_7().mb_3().text_sm().text_color(rgb(MINT)).child(m))
                    })
                    .child(content),
            )
    }
}

fn valid_session_key(key: &str) -> bool {
    key.starts_with("nvapi-") && (12..=256).contains(&key.len())
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::valid_session_key;

    #[test]
    fn session_credential_only_accepts_the_key_not_a_snippet() {
        let fake = ["nvapi", "ejemplo_1234"].join("-");
        assert!(valid_session_key(&fake));
        assert!(!valid_session_key(&format!("api_key = {fake:?}")));
        assert!(!valid_session_key(&format!("{fake}\n")));
        assert!(!valid_session_key("nvapi-"));
        assert!(!valid_session_key(&format!("{fake}{}", "x".repeat(256))));
    }
}

pub fn launch() {
    let preview = std::env::args().nth(1);
    application().with_assets(assets::Assets).run(move |cx| {
        init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let bounds = Bounds::centered(None, size(px(1100.), px(740.)), cx);
        open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Boddy".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(760.), px(560.))),
                ..Default::default()
            },
            cx,
            move |window, cx| {
                cx.new(|cx| {
                    let mut app = Studio::new(window, cx);
                    match preview.as_deref() {
                        Some("--profesor" | "--preview-profesor") => {
                            app.page = Page::Teacher;
                            append_log("profesor vista local");
                        }
                        Some("--preview-web") => {
                            app.query_web("¿Cómo compilo las pruebas sin ejecutarlas?".into(), cx)
                        }
                        Some("--preview-abstain") => {
                            app.query_web("¿Cuánta VRAM usa cargo test en mi RTX 3060?".into(), cx)
                        }
                        Some("--smoke-chat") => {
                            app.ask("hola".into(), cx)
                        }
                        Some("--smoke-creative") => {
                            app.mode = Mode::Creative;
                            app.ask("imagina una escena con museo y sombras".into(), cx);
                        }
                        _ => {}
                    }
                    app
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
