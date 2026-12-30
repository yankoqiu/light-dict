use super::*;
use gpui_component::input::Input;
use light_dict::catalog::{Book, CATALOG, Info};

const PAGE: usize = 7;
pub(super) struct Browser {
    book: Book,
    filter: Entity<InputState>,
    offset: usize,
    expanded: Option<usize>,
    confirm: bool,
    _changes: Subscription,
}

fn cover(b: Book) -> Div {
    let (label, color) = match b {
        Book::Ec => ("英", 0x1769bf),
        Book::Idioms => ("Id", 0xd06944),
        Book::Phrases => ("V", 0x14796e),
        Book::Webster => ("W", 0x8d4057),
        Book::Vocabulary => ("Aa", 0x6951af),
        _ => ("词", 0x426892),
    };
    row()
        .relative()
        .justify_center()
        .flex_shrink_0()
        .w(px(38.))
        .h(px(46.))
        .rounded(px(6.))
        .bg(rgb(color))
        .text_color(rgb(PAPER))
        .shadow_sm()
        .child(
            div()
                .absolute()
                .left(px(4.))
                .top_0()
                .bottom_0()
                .w(px(1.))
                .bg(rgba(0xffffff60)),
        )
        .child(
            div()
                .ml_1()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(17.))
                .child(label),
        )
}

fn bytes(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1} MB", n as f64 / 1_000_000.)
    } else {
        format!("{} KB", n.div_ceil(1000))
    }
}
fn count(n: usize) -> String {
    if n >= 1000 {
        format!("{},{:03}", n / 1000, n % 1000)
    } else {
        n.to_string()
    }
}
fn credit(b: Book) -> Div {
    row()
        .flex_wrap()
        .gap_1p5()
        .when_some(b.source(), |v, (name, url)| {
            v.child(link(("credit", b as usize), name, url))
        })
        .when(b.learning(), |v| {
            v.child(link(
                ("license", b as usize),
                "CC BY-NC 4.0 ↗",
                "https://creativecommons.org/licenses/by-nc/4.0/",
            ))
        })
        .when(b == Book::Ec, |v| {
            v.child(link(
                "ipa",
                "音标来源 ↗",
                "https://github.com/open-dict-data/ipa-dict",
            ))
        })
}
impl Panel {
    pub(crate) fn show_library(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.source == Source::Pick {
            self.send(Command::Library);
            return;
        }
        if self.editor.is_none() {
            self.show_settings(w, cx)
        }
        self.navigate(Page::Library, w, cx);
    }
    pub(super) fn watch_download(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.services.transfer().filter(|j| j.result().is_none()) else {
            return;
        };
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(125))
                    .await;
                let done = task.result().is_some();
                if weak.update(cx, |_, cx| cx.notify()).is_err() || done {
                    break;
                }
            }
        })
        .detach()
    }
    fn install_book(&mut self, b: Book, cx: &mut Context<Self>) {
        self.notice.clear();
        match self.services.download(b) {
            Ok(()) => self.watch_download(cx),
            Err(e) => self.notice = e.into(),
        }
        cx.notify()
    }
    pub(crate) fn browse_book(&mut self, book: Book, w: &mut Window, cx: &mut Context<Self>) {
        let filter = cx.new(|cx| InputState::new(w, cx).placeholder("输入单词开头，筛选词条"));
        let changes = cx.subscribe(&filter, |p, _, ev: &InputEvent, cx| {
            if let InputEvent::Change = ev
                && let Some(b) = &mut p.browser
            {
                b.offset = 0;
                b.expanded = None;
                cx.notify()
            }
        });
        filter.update(cx, |v, cx| v.focus(w, cx));
        self.browser = Some(Browser {
            book,
            filter,
            offset: 0,
            expanded: None,
            confirm: false,
            _changes: changes,
        });
        self.notice.clear();
        cx.notify();
    }
    pub(super) fn library_title(&self) -> &'static str {
        self.browser.as_ref().map_or("我的词典", |b| b.book.name())
    }
    fn book_row(&self, info: Info, cx: &Context<Self>) -> Div {
        let b = info.book;
        row()
            .gap_3()
            .px_2()
            .py_0()
            .child(
                row()
                    .id(("browse", b as usize))
                    .min_w_0()
                    .flex_1()
                    .gap_3()
                    .cursor_pointer()
                    .rounded_lg()
                    .p_2()
                    .hover(|v| v.bg(rgb(SOFT)))
                    .child(cover(b))
                    .child(
                        column()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(heading(b.name()))
                            .child(small(format!(
                                "{} 个词条   ·   {}",
                                count(info.count),
                                if info.managed {
                                    "已下载"
                                } else if b == Book::Sample {
                                    "内置"
                                } else {
                                    "本地"
                                }
                            ))),
                    )
                    .child(small("浏览").text_color(rgb(ACCENT)))
                    .child(icon(Glyph::Right, 14., ACCENT))
                    .on_click(cx.listener(move |p, _, w, cx| p.browse_book(b, w, cx))),
            )
            .child(toggle(
                ("enabled", b as usize),
                info.enabled,
                cx,
                move |p, _| {
                    p.notice = p
                        .services
                        .library()
                        .and_then(|mut lib| lib.toggle(b))
                        .err()
                        .unwrap_or_default()
                        .into();
                },
            ))
    }
    fn store_row(&self, b: Book, cx: &Context<Self>) -> Div {
        let task = self.services.transfer().filter(|j| j.book == b);
        let active = task.as_ref().filter(|j| j.result().is_none());
        let failed = task.as_ref().and_then(|j| j.result()).and_then(|r| r.err());
        let mut details = column().gap_0p5().flex_1().min_w_0().child(
            row()
                .flex_wrap()
                .child(heading(b.name()))
                .child(small(bytes(b.bytes()))),
        );
        if let Some(job) = active {
            let fraction = job.fraction().clamp(0., 1.);
            let state = if job.cancelled() {
                "正在取消…".into()
            } else if fraction >= 1. {
                "正在建立索引…".into()
            } else {
                format!("正在下载  {:.0}%", fraction * 100.)
            };
            details = details.child(small(state)).child(
                div().h(px(4.)).bg(rgb(SOFT)).rounded_full().child(
                    div()
                        .h_full()
                        .rounded_full()
                        .w(relative(fraction))
                        .bg(rgb(ACCENT)),
                ),
            );
        } else {
            details = details.child(
                small(failed.unwrap_or(b.description()))
                    .when(failed.is_some(), |v| v.text_color(rgb(0xb04727))),
            );
        }
        row()
            .gap_4()
            .px_3()
            .py_1p5()
            .child(cover(b))
            .child(details)
            .when(active.is_some(), |v| {
                v.child(button(
                    ("cancel", b as usize),
                    "取消",
                    false,
                    cx,
                    |p, _, _| {
                        if let Some(job) = p.services.transfer() {
                            job.cancel()
                        }
                    },
                ))
            })
            .when(active.is_none(), |v| {
                v.child(
                    row()
                        .id(("download", b as usize))
                        .cursor_pointer()
                        .rounded_full()
                        .bg(rgb(TINT))
                        .h(px(30.))
                        .px_3()
                        .gap_1()
                        .flex_shrink_0()
                        .text_size(px(13.))
                        .text_color(rgb(ACCENT))
                        .hover(|v| v.bg(rgb(0xd7eaff)))
                        .child(icon(Glyph::Download, 15., ACCENT))
                        .child(if failed.is_some() { "重试" } else { "下载" })
                        .on_click(cx.listener(move |p, _, _, cx| p.install_book(b, cx))),
                )
            })
    }
    pub(super) fn shelf(&self, cx: &Context<Self>) -> Div {
        let books = match self.services.library() {
            Ok(lib) => lib.list(),
            Err(e) => return column().child(small(e)),
        };
        if let Some(browser) = &self.browser
            && let Some(info) = books.iter().find(|i| i.book == browser.book)
        {
            return self.browse(browser, *info, cx);
        }
        let remaining = CATALOG
            .into_iter()
            .filter(|b| !books.iter().any(|i| i.book == *b))
            .collect::<Vec<_>>();
        let mut list = surface();
        for (i, info) in books.iter().copied().enumerate() {
            if i > 0 {
                list = list.child(rule())
            }
            list = list.child(self.book_row(info, cx));
        }
        let mut more = surface();
        for (i, b) in remaining.iter().enumerate() {
            if i > 0 {
                more = more.child(rule())
            }
            more = more.child(self.store_row(*b, cx));
        }
        column()
            .gap_2()
            .child(
                row()
                    .justify_between()
                    .child(heading("已安装"))
                    .child(small(format!(
                        "已启用 {} 部",
                        books.iter().filter(|i| i.enabled).count()
                    ))),
            )
            .child(list)
            .when(!remaining.is_empty(), |v| {
                v.child(
                    row()
                        .mt_2()
                        .justify_between()
                        .child(heading("在线词典"))
                        .child(small("下载后即可离线查询")),
                )
                .child(more)
            })
            .when(!remaining.is_empty(), |v| {
                v.child(
                    column()
                        .gap_1()
                        .child(
                            row()
                                .flex_wrap()
                                .when(
                                    remaining.contains(&Book::Ec)
                                        || remaining.contains(&Book::Webster),
                                    |s| s.child(small("来源")),
                                )
                                .when(remaining.contains(&Book::Ec), |s| s.child(credit(Book::Ec)))
                                .when(remaining.contains(&Book::Webster), |s| {
                                    s.child(credit(Book::Webster))
                                }),
                        )
                        .when(remaining.iter().any(|b| b.learning()), |v| {
                            v.child(
                                row()
                                    .flex_wrap()
                                    .child(credit(Book::Phrases))
                                    .child(small("仅供非商业使用，已转换为本机索引。")),
                            )
                        }),
                )
            })
    }
    fn browse(&self, b: &Browser, info: Info, cx: &Context<Self>) -> Div {
        let filter = b.filter.read(cx).value();
        let entries = self
            .services
            .library()
            .and_then(|lib| lib.database(b.book)?.browse(&filter, b.offset, PAGE + 1));
        let body = column()
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(small(format!("{} 个词条", count(info.count))))
                    .child(credit(b.book)),
            )
            .when(b.book.learning(), |v| {
                v.child(small("仅供非商业使用，原始数据已转换为词条索引。"))
            })
            .child(
                row()
                    .bg(rgb(SOFT))
                    .rounded(px(10.))
                    .h(px(38.))
                    .px_3()
                    .child(icon(Glyph::Search, 18., MUTED))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&b.filter)
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false),
                        ),
                    )
                    .when(!filter.is_empty(), |v| {
                        v.child(tool("clear", Glyph::Close, "清空", cx, |p, w, cx| {
                            if let Some(b) = &p.browser {
                                b.filter.update(cx, |v, cx| {
                                    v.set_value("", w, cx);
                                    v.focus(w, cx)
                                });
                            }
                        }))
                    }),
            );
        let rows = match entries {
            Ok(r) => r,
            Err(e) => return body.child(small(e)),
        };
        let mut items = surface();
        let shown = rows.len().min(PAGE);
        if shown == 0 {
            items = items.child(small("没有匹配的词条，试试更短的前缀。").p_4());
        }
        for (i, (word, brief)) in rows.iter().take(PAGE).enumerate() {
            let selected = b.expanded == Some(i);
            let details = if selected {
                self.services
                    .library()
                    .ok()
                    .and_then(|lib| {
                        lib.database(b.book)
                            .ok()?
                            .lookup(word)
                            .ok()?
                            .into_iter()
                            .find(|e| e.word == *word)
                    })
                    .map(|e| e.senses)
                    .unwrap_or_else(|| brief.clone())
            } else {
                brief.replace('\n', " ")
            };
            let summary = if selected {
                column()
                    .gap_1()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(word.clone()))
                    .child(
                        div()
                            .line_height(px(22.))
                            .child(Label::new(details).selectable(true)),
                    )
            } else {
                row()
                    .child(
                        div()
                            .w(px(136.))
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .font_weight(FontWeight::MEDIUM)
                            .child(word.clone()),
                    )
                    .child(
                        small(details)
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis(),
                    )
            };
            items = items.child(
                row()
                    .id(("item", i))
                    .rounded_md()
                    .px_3()
                    .py_2p5()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|v| v.bg(rgb(SOFT)))
                    .when(selected, |v| v.bg(rgb(TINT)))
                    .child(summary.flex_1().min_w_0())
                    .child(icon(
                        if selected { Glyph::Down } else { Glyph::Right },
                        14.,
                        MUTED,
                    ))
                    .on_click(cx.listener(move |p, _, _, cx| {
                        if let Some(b) = &mut p.browser {
                            b.expanded = (!selected).then_some(i)
                        }
                        cx.notify()
                    })),
            );
        }
        let book = b.book;
        body.child(items).child(
            row()
                .justify_between()
                .when(info.managed, |v| {
                    v.child(tool(
                        "uninstall",
                        Glyph::Trash,
                        if b.confirm {
                            "确认移除"
                        } else {
                            "移除词典"
                        },
                        cx,
                        move |p, _, _| {
                            if let Some(b) = &mut p.browser
                                && !b.confirm
                            {
                                b.confirm = true;
                                return;
                            }
                            let r = p.services.library().and_then(|mut lib| lib.remove(book));
                            match r {
                                Ok(()) => {
                                    p.browser = None;
                                    p.notice = "已移除下载的词典".into()
                                }
                                Err(e) => p.notice = e.into(),
                            }
                        },
                    ))
                })
                .child(div().flex_1())
                .when(b.offset > 0, |v| {
                    v.child(button("prev", "上一页", false, cx, |p, _, _| {
                        p.turn_page(false)
                    }))
                })
                .when(shown > 0, |v| {
                    v.child(small(format!("{} – {}", b.offset + 1, b.offset + shown)))
                })
                .when(rows.len() > PAGE, |v| {
                    v.child(button("next", "下一页", false, cx, |p, _, _| {
                        p.turn_page(true)
                    }))
                }),
        )
    }
    fn turn_page(&mut self, forward: bool) {
        if let Some(b) = &mut self.browser {
            b.offset = if forward {
                b.offset + PAGE
            } else {
                b.offset.saturating_sub(PAGE)
            };
            b.expanded = None;
            b.confirm = false;
        }
    }
}
