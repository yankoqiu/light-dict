use super::*;
use light_dict::dictionary::Sense;

fn tag(pos: &str, cx: &App) -> Div {
    let c = palette(cx);
    row()
        .flex_shrink_0()
        .justify_center()
        .min_w(px(36.))
        .min_h(px(22.))
        .px_1p5()
        .rounded(px(6.))
        .bg(rgb(c.highlight))
        .text_color(rgb(c.accent))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(pos.to_owned())
}

fn example(sense: &Sense, i: usize, cx: &App) -> Option<Div> {
    let (en, zh) = sense.example.as_ref()?;
    let c = palette(cx);
    Some(
        column()
            .gap_0p5()
            .min_w_0()
            .pl_3()
            .border_l_2()
            .border_color(rgb(c.highlight))
            .text_size(px(13.))
            .line_height(px(20.))
            .child(
                Label::new(en.clone())
                    .id(("example-en", i))
                    .selectable(true)
                    .text_color(rgb(c.text)),
            )
            .when(!zh.is_empty(), |v| {
                v.child(
                    Label::new(zh.clone())
                        .id(("example-zh", i))
                        .selectable(true)
                        .text_color(rgb(c.muted)),
                )
            }),
    )
}

fn meaning(s: &Sense) -> &str {
    if s.zh.is_empty() { &s.en } else { &s.zh }
}

pub(in crate::ui) fn brief_example(entry: &Entry) -> Option<&Sense> {
    let has_main = entry.readings.iter().any(|s| s.phrase.is_empty());
    entry.readings.iter().find(|s| {
        (!has_main || s.phrase.is_empty())
            && !s.zh.is_empty()
            && s.example.as_ref().is_some_and(|(en, zh)| {
                !zh.is_empty() && en.chars().count() <= 105 && zh.chars().count() <= 68
            })
    })
}

fn brief(entry: &Entry, show_example: bool, cx: &App) -> Div {
    let c = palette(cx);
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    let has_main = entry.readings.iter().any(|s| s.phrase.is_empty());
    for s in &entry.readings {
        if has_main && !s.phrase.is_empty() {
            continue;
        }
        let pos = if s.phrase.is_empty() {
            s.pos.as_str()
        } else {
            "phr."
        };
        if let Some((_, list)) = groups.iter_mut().find(|(part, _)| *part == pos) {
            if list.len() < 2 && !list.contains(&meaning(s)) {
                list.push(meaning(s));
            }
        } else if groups.len() < 3 {
            groups.push((pos, vec![meaning(s)]));
        }
    }
    let mut body = column().gap_2();
    for (i, (pos, items)) in groups.into_iter().enumerate() {
        let text = short(&items.join("；"), 56);
        body = body.child(
            row()
                .items_start()
                .gap_2()
                .when(!pos.is_empty(), |v| v.child(tag(pos, cx)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(15.))
                        .line_height(px(23.))
                        .text_color(rgb(c.ink))
                        .child(Label::new(text).id(("brief", i)).selectable(true)),
                ),
        );
    }
    if let Some(one) = entry.readings.first()
        && entry.readings.len() == 1
        && !one.zh.is_empty()
        && !one.en.is_empty()
    {
        body = body.child(
            div()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(rgb(c.text))
                .child(
                    Label::new(short(&one.en, 160))
                        .id("en-definition")
                        .selectable(true),
                ),
        );
    }
    if !show_example {
        return body;
    }
    body.when_some(
        brief_example(entry).and_then(|s| example(s, 0, cx)),
        |v, e| v.child(e.mt_1()),
    )
}

// The pronunciation controls already show the headword's IPA. Keep the
// original transcript intact for copying and preserve any alternate readings.
fn transcript(entry: &Entry) -> String {
    let mut body = String::with_capacity(entry.senses.len());
    let mut after_translation = false;
    for line in entry.senses.lines() {
        if body.is_empty() {
            let rest = line.strip_prefix(&entry.word).unwrap_or(line).trim();
            let ipa = rest
                .strip_prefix("BrE ")
                .or_else(|| rest.strip_prefix("NAmE "))
                .unwrap_or(rest);
            if rest.is_empty()
                || (ipa.starts_with('/')
                    && ipa.ends_with('/')
                    && [entry.uk.as_deref(), entry.us.as_deref()]
                        .contains(&Some(ipa.trim_matches('/'))))
            {
                continue;
            }
        } else {
            body.push('\n');
        }
        let translated = line.contains(query::is_han);
        if after_translation && !translated {
            body.push('\n');
        }
        body.push_str(line);
        after_translation = translated;
    }
    body
}

fn detail(entry: &Entry, cx: &App) -> Div {
    let c = palette(cx);
    let mut block = column().gap_3();
    let mut last_phrase = "";
    let mut last_pos = "";
    let mut i = 0;
    for (idx, s) in entry.readings.iter().enumerate() {
        if s.pos != last_pos || s.phrase != last_phrase || idx == 0 {
            if idx > 0 {
                block = block.child(rule(cx));
            }
            last_pos = &s.pos;
            last_phrase = &s.phrase;
            i = 0;
        }
        i += 1;
        let mut item = column().gap_1().min_w_0();
        if !s.phrase.is_empty() && i == 1 {
            item = item.child(
                Label::new(s.phrase.clone())
                    .id(("phrase", idx))
                    .selectable(true)
                    .text_color(rgb(c.accent))
                    .font_weight(FontWeight::SEMIBOLD),
            );
        }
        let header = row()
            .items_start()
            .gap_2()
            .when(!s.pos.is_empty() && s.phrase.is_empty(), |v| {
                v.child(tag(&s.pos, cx))
            })
            .when(entry.readings.len() > 1 && s.phrase.is_empty(), |v| {
                v.child(
                    small(cx, format!("{i}."))
                        .line_height(px(22.))
                        .text_color(rgb(c.muted)),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .text_color(rgb(c.ink))
                    .child(
                        Label::new(meaning(s).to_owned())
                            .id(("definition", idx))
                            .selectable(true)
                            .font_weight(FontWeight::MEDIUM),
                    ),
            );
        item = item.child(header);
        if !s.zh.is_empty() && !s.en.is_empty() {
            item = item.child(
                div()
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .text_color(rgb(c.text))
                    .child(
                        Label::new(s.en.clone())
                            .id(("explanation", idx))
                            .selectable(true),
                    ),
            );
        }
        block = block.child(item.when_some(example(s, idx, cx), |v, e| v.child(e.mt_1())));
    }
    block
}

impl Panel {
    pub(crate) fn preview_article(&mut self, page: i32, cx: &mut Context<Self>) {
        assert!(self.services.preview);
        let source = match page {
            60 => light_dict::catalog::Book::MerriamWebster,
            61 => light_dict::catalog::Book::Cambridge,
            _ => light_dict::catalog::Book::Oxford,
        };
        self.selected = self
            .entries
            .iter()
            .position(|entry| entry.book == source.name())
            .expect("MDX preview entry");
        assert!(!self.entries[self.selected].readings.is_empty());
        self.definition_view = match page {
            57 => DefinitionView::Brief,
            59 => DefinitionView::Full,
            _ => DefinitionView::Details,
        };
        cx.notify();
    }

    pub(super) fn article(&self, entry: &Entry, cx: &Context<Self>) -> Div {
        use DefinitionView::*;
        let c = palette(cx);
        let view = self.definition_view;
        const SHORT: f32 = 46.;
        const LONG: f32 = 70.;
        const GAP: f32 = 4.;
        let target = match view {
            Brief => 0.,
            Details => SHORT + GAP,
            Full => SHORT + LONG + 2. * GAP,
        };
        let marker = motion::glide(
            div()
                .absolute()
                .top_0()
                .h(px(25.))
                .rounded_md()
                .bg(rgb(c.tint)),
            "definition-marker",
            target,
            self.config.motion,
            |v, x| {
                let width = SHORT + (LONG - SHORT) * (x / (SHORT + GAP)).clamp(0., 1.);
                v.left(px(x)).w(px(width))
            },
        );
        let tabs = row().relative().gap(px(GAP)).child(marker).children(
            [(Brief, "简明"), (Details, "详细释义"), (Full, "词典全文")].map(|(mode, title)| {
                row()
                    .id(title)
                    .rounded_md()
                    .w(px(if mode == Brief { SHORT } else { LONG }))
                    .justify_center()
                    .h(px(25.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .text_color(rgb(if view == mode { c.accent } else { c.muted }))
                    .when(view == mode, |v| v.font_weight(FontWeight::SEMIBOLD))
                    .when(view != mode, |v| {
                        v.hover(move |s| s.text_color(rgb(c.accent)))
                    })
                    .child(title)
                    .on_click(cx.listener(move |p, _, _, cx| {
                        p.definition_view = mode;
                        cx.notify();
                    }))
            }),
        );
        let content = match view {
            Brief => brief(entry, self.sense.is_none(), cx),
            Details => detail(entry, cx),
            Full => column()
                .gap_2()
                .text_color(rgb(c.text))
                .text_size(px(14.))
                .line_height(px(22.))
                .child(
                    Label::new(transcript(entry))
                        .id("entry-transcript")
                        .selectable(true),
                ),
        };
        let mut block = column().gap_2p5().child(tabs);
        if view != Brief
            && let Some(bytes) = &entry.illustration
        {
            let picture = Arc::new(Image::from_bytes(ImageFormat::Png, bytes.clone()));
            block = block.child(
                img(picture)
                    .w_full()
                    .h(px(120.))
                    .object_fit(ObjectFit::Contain),
            );
        }
        block.child(motion::swap(
            content,
            "definition-body",
            view as usize,
            self.config.motion,
        ))
    }
}
