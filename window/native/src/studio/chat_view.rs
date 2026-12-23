use super::*;

impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::Local => "Boddy",
            Self::Creative => "Creativo",
            Self::Cpu => "Memoria",
            Self::Qwen => "Qwen",
        }
    }
    fn detail(self) -> &'static str {
        match self {
            Self::Local => "Motor local · diálogo y acciones con confirmación",
            Self::Creative => "Experimental · generación neuronal propia",
            Self::Cpu => "SUPER GRAFO · consulta de evidencia",
            Self::Qwen => "Modelo externo al núcleo · ejecución local",
        }
    }
}

fn local_history(q: &str, history: &[(bool, String, Mode)]) -> Vec<serde_json::Value> {
    // Studio has just appended the current question. Take only prior complete
    // contiguous Local pairs, not other modes, open requests or approvals.
    let Some((true, last, Mode::Local)) = history.last() else {
        return Vec::new();
    };
    if last != q {
        return Vec::new();
    }
    let mut tail = Vec::new();
    let mut previous = &history[..history.len() - 1];
    while previous.len() >= 2 && tail.len() < 6 {
        let end = previous.len();
        let ((true, user, Mode::Local), (false, assistant, Mode::Local)) =
            (&previous[end - 2], &previous[end - 1])
        else {
            break;
        };
        if user.len() > 1000
            || assistant.len() > 1000
            || user.trim().is_empty()
            || assistant.trim().is_empty()
        {
            break;
        }
        let mut candidate = vec![
            json!({"role":"user","content":user}),
            json!({"role":"assistant","content":assistant}),
        ];
        candidate.extend(tail.iter().cloned());
        if serde_json::to_vec(&candidate).map_or(true, |b| b.len() > 2300)
            || serde_json::to_vec(&json!({"question":q,"history":candidate}))
                .map_or(true, |b| b.len() > 4096)
        {
            break;
        }
        tail = candidate;
        previous = &previous[..end - 2];
    }
    tail
}
fn chat_request(
    mode: Mode,
    q: &str,
    history: &[(bool, String, Mode)],
) -> (&'static str, serde_json::Value) {
    match mode {
        Mode::Local => (
            "dialogo",
            json!({"question":q,"history":local_history(q,history)}),
        ),
        Mode::Creative => ("dialogo", json!({"question":format!("/crear {q}")})),
        Mode::Cpu => ("decision", json!({"pregunta":q})),
        Mode::Qwen => {
            let mut tail: Vec<_> = history
                .iter()
                .rev()
                .filter(|(_, _, m)| *m == Mode::Qwen)
                .take(17)
                .map(|(u, t, _)| json!({"role":if *u {"user"}else{"assistant"},"content":t}))
                .collect();
            tail.reverse();
            if tail.first().is_some_and(|m| m["role"] == "assistant") {
                tail.remove(0);
            }
            (
                "chat",
                json!({"messages":tail,"context_tokens":4096,"max_tokens":512}),
            )
        }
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

impl Studio {
    pub(super) fn ask(&mut self, q: String, cx: &mut Context<Self>) {
        let mode = self.mode;
        self.messages.push((true, q.clone(), mode));
        let (command, request) = chat_request(mode, &q, &self.messages);
        self.request(q, mode, command, request, cx);
    }
    fn request(
        &mut self,
        q: String,
        mode: Mode,
        command: &'static str,
        request: serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        self.pending = true;
        self.error = None;
        self.notice = None;
        self.pending_pc = None;
        self.scroll.scroll_to_bottom();
        cx.notify();
        let services = self.services.clone();
        let task = cx
            .background_executor()
            .spawn(async move { services.call(command, &request) });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |this, cx| {
                this.pending = false;
                match result {
                    Ok(v) => {
                        let mut text = match v["status"].as_str() {
                            Some("confirmation_required") if mode == Mode::Local => {
                                let action = v["action"].as_str().unwrap_or("");
                                let model = v["model"].as_str().unwrap_or("");
                                if let Some(label) =
                                    action_label(action).filter(|_| !model.is_empty())
                                {
                                    if this.page == Page::Chat {
                                        this.pending_pc =
                                            Some((q, model.to_owned(), action.to_owned()));
                                    }
                                    format!(
                                        "Propuesta: {label}.\n{}\nNo ejecuté nada.",
                                        v["plan"]["description"]
                                            .as_str()
                                            .or_else(|| v["plan"]["program"].as_str())
                                            .unwrap_or("")
                                    )
                                } else {
                                    "Acción no reconocida; no ejecuté nada.".into()
                                }
                            }
                            Some("completed") => format!(
                                "{} · completado.\n{}",
                                action_label(v["action"].as_str().unwrap_or(""))
                                    .unwrap_or("Acción"),
                                serde_json::to_string_pretty(&v["result"])
                                    .unwrap_or_default()
                                    .chars()
                                    .take(2400)
                                    .collect::<String>()
                            ),
                            Some("abstained") => v["reason"]
                                .as_str()
                                .unwrap_or("No tengo evidencia suficiente para eso.")
                                .to_owned(),
                            _ => v["content"]
                                .as_str()
                                .unwrap_or("No recibí texto de Boddy.")
                                .to_owned(),
                        };
                        if let Some(sources) = v["knowledge"]["fuentes"].as_array() {
                            for source in sources {
                                if let (Some(path), Some(line)) =
                                    (source["ruta"].as_str(), source["linea"].as_u64())
                                {
                                    text.push_str(&format!("\nFuente: {path}:{line}"));
                                }
                            }
                        }
                        this.messages.push((false, text, mode));
                        if mode == Mode::Qwen {
                            this.engine_ready = true;
                        }
                        append_log(match mode {
                            Mode::Local => "studio dialogo ok",
                            Mode::Creative => "studio creativo ok",
                            Mode::Cpu => "decision ok",
                            Mode::Qwen => "chat ok",
                        });
                    }
                    Err(e) => {
                        this.error = Some(e);
                        append_log("studio chat error");
                    }
                }
                this.scroll.scroll_to_bottom();
                cx.notify();
            });
        })
        .detach();
    }
    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        if let Some((q, model, action)) = self.pending_pc.take() {
            let request = json!({"question":q,"model":model,"confirmed":action});
            self.request(q, Mode::Local, "dialogo", request, cx);
        }
    }

    fn mode_button(&self, m: Mode, id: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.mode == m;
        div()
            .id(id)
            .rounded(px(7.))
            .px_3()
            .py_1()
            .text_sm()
            .cursor_pointer()
            .bg(rgb(if active { SOFT } else { BG }))
            .text_color(rgb(if active { VIOLET } else { MUTED }))
            .hover(|s| s.bg(rgb(RAISED)))
            .child(m.label())
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.pending && (m != Mode::Cpu || this.graph) {
                    this.mode = m;
                    this.pending_pc = None;
                    this.error = None;
                    cx.notify();
                }
            }))
    }
    pub(super) fn chat(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut timeline = div()
            .id("timeline")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .w_full()
            .px_5()
            .pt_5()
            .pb_3();
        if self.messages.is_empty() {
            timeline = timeline.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(px(680.))
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .size(px(44.))
                                    .rounded(px(14.))
                                    .bg(rgb(SOFT))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(rgb(VIOLET))
                                    .font_weight(FontWeight::BOLD)
                                    .text_xl()
                                    .child("B"),
                            )
                            .child(
                                div()
                                    .text_size(px(32.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Hola, Eddi."),
                            )
                            .child(
                                div()
                                    .text_color(rgb(MUTED))
                                    .child("¿Qué vamos a construir hoy?"),
                            )
                            .child(
                                div()
                                    .pt_3()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(
                                        Button::new("starter-hello")
                                            .outline()
                                            .label("Conocer a Boddy")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if !this.pending && this.cli {
                                                    this.mode = Mode::Local;
                                                    this.ask("quién eres".into(), cx);
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("starter-creative")
                                            .outline()
                                            .label("Crear una idea")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if !this.pending && this.cli {
                                                    this.mode = Mode::Creative;
                                                    this.ask(
                                                        "imagina una escena con museo y sombras"
                                                            .into(),
                                                        cx,
                                                    );
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("starter-study")
                                            .outline()
                                            .label("Escuela web")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.select(Page::Web, cx)
                                            })),
                                    ),
                            ),
                    ),
            );
        } else {
            timeline = timeline.child(
                div().w_full().flex().justify_center().child(
                    div()
                        .w_full()
                        .max_w(px(760.))
                        .flex()
                        .flex_col()
                        .gap_5()
                        .children(self.messages.iter().map(|(user, t, mode)| {
                            if *user {
                                div().w_full().flex().justify_end().child(
                                    div()
                                        .max_w(px(520.))
                                        .rounded(px(17.))
                                        .bg(rgb(RAISED))
                                        .px_4()
                                        .py_3()
                                        .text_size(px(15.))
                                        .child(t.clone()),
                                )
                            } else {
                                div()
                                    .w_full()
                                    .flex()
                                    .items_start()
                                    .gap_3()
                                    .child(
                                        div()
                                            .size(px(30.))
                                            .flex_shrink_0()
                                            .rounded(px(9.))
                                            .bg(rgb(SOFT))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_color(rgb(VIOLET))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("B"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_sm()
                                                            .child("Boddy"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(rgb(MUTED))
                                                            .child(mode.label()),
                                                    ),
                                            )
                                            .child(div().text_size(px(15.)).child(t.clone())),
                                    )
                            }
                        }))
                        .when(self.pending, |v| {
                            v.child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(VIOLET))
                                    .child("Boddy está pensando…"),
                            )
                        }),
                ),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .w_full()
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .px_5()
                    .py_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Conversación"),
                            )
                            .child(div().text_xs().text_color(rgb(MINT)).child("● Local")),
                    )
                    .child(
                        Button::new("new-chat")
                            .ghost()
                            .label("+ Nuevo chat")
                            .disabled(self.pending)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.messages.clear();
                                this.pending_pc = None;
                                this.error = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(timeline)
            .child(
                div().w_full().flex().justify_center().px_5().pb_3().child(
                    div()
                        .w_full()
                        .max_w(px(760.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .when(self.pending_pc.is_some(), |v| {
                            v.child(
                                div()
                                    .p_3()
                                    .rounded(px(10.))
                                    .border_1()
                                    .border_color(rgb(VIOLET))
                                    .bg(rgb(PANEL))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_sm()
                                            .child("¿Confirmar la acción propuesta?"),
                                    )
                                    .child(
                                        Button::new("cancel-pc")
                                            .ghost()
                                            .label("Cancelar")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pending_pc = None;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("confirm-pc")
                                            .primary()
                                            .label("Confirmar")
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.confirm(cx)),
                                            ),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .rounded(px(18.))
                                .border_1()
                                .border_color(rgb(LINE))
                                .bg(rgb(PANEL))
                                .p_3()
                                .child(
                                    Textarea::new(&self.chat_input)
                                        .appearance(false)
                                        .disabled(self.pending),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .pt_2()
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .gap_1()
                                                .child(self.mode_button(
                                                    Mode::Local,
                                                    "mode-local",
                                                    cx,
                                                ))
                                                .child(self.mode_button(
                                                    Mode::Creative,
                                                    "mode-creative",
                                                    cx,
                                                ))
                                                .child(self.mode_button(Mode::Cpu, "mode-cpu", cx))
                                                .child(self.mode_button(
                                                    Mode::Qwen,
                                                    "mode-qwen",
                                                    cx,
                                                )),
                                        )
                                        .child(
                                            Button::new("send")
                                                .primary()
                                                .label(if self.pending {
                                                    "…"
                                                } else {
                                                    "Enviar ↑"
                                                })
                                                .disabled(self.pending || !self.cli)
                                                .on_click(cx.listener(|this, _, w, cx| {
                                                    this.send_chat(w, cx)
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .flex()
                                .justify_center()
                                .child(self.mode.detail()),
                        ),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Mode, chat_request};
    use serde_json::json;
    #[test]
    fn modes_route_to_distinct_services_and_never_confirm_automatically() {
        let history = vec![
            (true, "hola".into(), Mode::Local),
            (true, "hello".into(), Mode::Qwen),
        ];
        assert_eq!(
            chat_request(Mode::Local, "hola", &history),
            ("dialogo", json!({"question":"hola","history":[]}))
        );
        assert_eq!(
            chat_request(Mode::Creative, "imagine a garden", &history).1["question"],
            "/crear imagine a garden"
        );
        assert_eq!(chat_request(Mode::Cpu, "hola", &history).0, "decision");
        assert_eq!(
            chat_request(Mode::Qwen, "hello", &history).1["messages"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
    #[test]
    fn context_is_recent_complete_local_pairs_only() {
        let h = vec![
            (true, "private other mode".into(), Mode::Qwen),
            (false, "never sent".into(), Mode::Qwen),
            (true, "Rust".into(), Mode::Local),
            (false, "Systems language".into(), Mode::Local),
            (true, "¿Y para OS?".into(), Mode::Local),
        ];
        let p = chat_request(Mode::Local, "¿Y para OS?", &h).1;
        assert_eq!(
            p["history"],
            json!([{"role":"user","content":"Rust"},{"role":"assistant","content":"Systems language"}])
        );
        assert!(p.get("confirmed").is_none());
        assert_eq!(
            chat_request(Mode::Local, "new", &[(true, "new".into(), Mode::Local)]).1["history"],
            json!([])
        );
        let mut big = h;
        big[3].1 = "x".repeat(1001);
        assert_eq!(
            chat_request(Mode::Local, "¿Y para OS?", &big).1["history"],
            json!([])
        );
    }
}
