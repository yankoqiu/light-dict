use super::*;
use gpui_component::input::Input;
use light_dict::catalog::{Book, CATALOG, Info, PersonalSource};

const PAGE: usize = 7;
fn control(action: &str, book: Book) -> SharedString {
    format!("{action}-{}", book.id()).into()
}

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
        Book::OpenWordNet => ("En", 0x245892),
        Book::WordNet => ("Wn", 0x145b56),
        Book::Idioms => ("Id", 0xd06944),
        Book::Phrases => ("V", 0x14796e),
        Book::Webster => ("W", 0x8d4057),
        Book::Cambridge => ("C", 0x264888),
        Book::Oxford => ("O", 0x102c52),
        Book::MerriamWebster => ("M", 0x922c41),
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
        .text_color(rgb(0xffffff))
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
fn credit(cx: &App, b: Book) -> Div {
    row()
        .flex_wrap()
        .gap_1p5()
        .when_some(b.source(), |v, (name, url)| {
            v.child(link(cx, control("credit", b), name, url))
        })
        .when(b == Book::OpenWordNet, |v| {
            v.child(link(
                cx,
                "oewn-license",
                "CC BY 4.0 ↗",
                "https://creativecommons.org/licenses/by/4.0/",
            ))
        })
        .when(b.learning(), |v| {
            v.child(link(
                cx,
                control("license", b),
                "CC BY-NC 4.0 ↗",
                "https://creativecommons.org/licenses/by-nc/4.0/",
            ))
        })
        .when(b == Book::Ec, |v| {
            v.child(link(
                cx,
                "ipa",
                "音标来源 ↗",
                "https://github.com/open-dict-data/ipa-dict",
            ))
        })
}
impl Panel {
    pub(super) fn filtering_with_ime(&self, cx: &App) -> bool {
        self.page == Page::Library
            && self
                .browser
                .as_ref()
                .is_some_and(|b| b.filter.read(cx).is_composing())
    }
    pub(crate) fn show_library(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
                let result = task.result();
                if weak
                    .update(cx, |panel, cx| {
                        if panel.page == Page::Library
                            && task.book == Book::UserDictionary
                            && result == Some(Ok(()))
                        {
                            panel.flash("已导入词典，可在「已安装」中查看", cx);
                        } else {
                            cx.notify();
                        }
                    })
                    .is_err()
                    || result.is_some()
                {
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
            Err(e) => self.flash(e, cx),
        }
        cx.notify()
    }
    fn pick_dictionary(&mut self, book: Book, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 MDX 或 CSV 词典".into()),
        });
        cx.spawn(async move |weak, cx| {
            let result = picker.await;
            let _ = weak.update(cx, |panel, cx| {
                let path = match result {
                    Ok(Ok(Some(paths))) => paths.into_iter().next(),
                    Ok(Ok(None)) => return,
                    _ => return panel.flash("无法打开文件选择窗口", cx),
                };
                if let Some(path) = path {
                    panel.notice.clear();
                    match panel.services.import_book(book, path) {
                        Ok(()) => panel.watch_download(cx),
                        Err(e) => panel.flash(e, cx),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }
    fn import_row(&self, book: Book, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let task = self.services.transfer().filter(|job| job.book == book);
        let active = task.as_ref().filter(|job| job.result().is_none());
        let error = task
            .as_ref()
            .and_then(|job| job.result())
            .and_then(|r| r.err());
        let hint = match active {
            Some(job) if job.cancelled() => "正在取消…",
            Some(_) => "正在建立本地索引…",
            None => error.unwrap_or("选择本机 MDX 或 CSV 文件"),
        };
        row()
            .gap_4()
            .px_3()
            .py_1p5()
            .child(cover(book))
            .child(
                column()
                    .gap_0p5()
                    .flex_1()
                    .min_w_0()
                    .child(heading(book.name()))
                    .child(small(cx, hint).when(error.is_some(), |v| v.text_color(rgb(c.danger)))),
            )
            .child(button(
                control("import", book),
                if active.is_some() { "取消" } else { "导入" },
                false,
                cx,
                move |panel, _, cx| {
                    if let Some(job) = panel
                        .services
                        .transfer()
                        .filter(|job| job.book == book && job.result().is_none())
                    {
                        job.cancel();
                        cx.notify();
                    } else {
                        panel.pick_dictionary(book, cx);
                    }
                },
            ))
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
    pub(super) fn library_title(&self) -> String {
        self.browser
            .as_ref()
            .and_then(|b| {
                self.services
                    .library()
                    .ok()
                    .map(|lib| lib.name(b.book).to_owned())
            })
            .unwrap_or_else(|| "我的词典".to_owned())
    }
    fn book_row(&self, info: &Info, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let b = info.book;
        row()
            .gap_3()
            .px_2()
            .py_0()
            .child(
                row()
                    .id(control("browse", b))
                    .min_w_0()
                    .flex_1()
                    .gap_3()
                    .cursor_pointer()
                    .rounded_lg()
                    .p_2()
                    .hover(move |v| v.bg(rgb(c.soft)))
                    .child(cover(b))
                    .child(
                        column()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(heading(info.name.clone()).truncate())
                            .child(small(
                                cx,
                                format!(
                                    "{} 个词条   ·   {}",
                                    count(info.count),
                                    if matches!(b, Book::UserDictionary | Book::Personal(_)) {
                                        "本地导入"
                                    } else if info.managed {
                                        "已下载"
                                    } else if b == Book::Sample {
                                        "内置"
                                    } else {
                                        "本地"
                                    }
                                ),
                            )),
                    )
                    .child(small(cx, "浏览").text_color(rgb(c.accent)))
                    .child(icon(Glyph::Right, 14., c.accent))
                    .on_click(cx.listener(move |p, _, w, cx| p.browse_book(b, w, cx))),
            )
            .child(toggle(
                control("enabled", b),
                info.enabled,
                cx,
                move |p, cx| {
                    let result = p.services.library().and_then(|mut lib| lib.toggle(b));
                    p.flash(result.err().unwrap_or_default(), cx);
                },
            ))
    }
    fn store_row(&self, b: Book, source: Option<&PersonalSource>, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let task = self.services.transfer().filter(|j| j.book == b);
        let active = task.as_ref().filter(|j| j.result().is_none());
        let failed = task.as_ref().and_then(|j| j.result()).and_then(|r| r.err());
        let size = active
            .map(|job| job.total_bytes())
            .filter(|&n| n > 0)
            .unwrap_or_else(|| source.map_or_else(|| b.bytes(), PersonalSource::bytes));
        let mut details = column().gap_0p5().flex_1().min_w_0().child(
            row()
                .flex_wrap()
                .gap_2()
                .child(heading(b.name()))
                .child(small(cx, bytes(size))),
        );
        if let Some(job) = active {
            let fraction = job.fraction().clamp(0., 1.);
            let state = if job.cancelled() {
                "正在取消…".into()
            } else if job.total_bytes() == 0 || fraction >= 1. {
                "正在安装词典…".into()
            } else if job.using_fallback() {
                format!("正从备用来源下载  {:.0}%", fraction * 100.)
            } else {
                format!("正在下载  {:.0}%", fraction * 100.)
            };
            details = details
                .child(small(cx, state))
                .when(job.total_bytes() > 0, |v| {
                    v.child(
                        div().h(px(4.)).bg(rgb(c.soft)).rounded_full().child(
                            div()
                                .h_full()
                                .rounded_full()
                                .w(relative(fraction))
                                .bg(rgb(c.accent)),
                        ),
                    )
                });
        } else {
            let description = source.map_or_else(|| b.description(), |s| s.edition.as_str());
            details = details.child(
                small(cx, failed.unwrap_or(description).to_owned())
                    .when(failed.is_some(), |v| v.text_color(rgb(c.danger))),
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
                    control("cancel", b),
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
                        .id(control("download", b))
                        .cursor_pointer()
                        .rounded_full()
                        .bg(rgb(c.tint))
                        .h(px(30.))
                        .px_3()
                        .gap_1()
                        .flex_shrink_0()
                        .text_size(px(13.))
                        .text_color(rgb(c.accent))
                        .hover(move |v| v.bg(rgb(c.highlight)))
                        .child(icon(Glyph::Download, 15., c.accent))
                        .child(if failed.is_some() { "重试" } else { "下载" })
                        .on_click(cx.listener(move |p, _, _, cx| p.install_book(b, cx))),
                )
            })
    }
    pub(super) fn shelf(&self, cx: &Context<Self>) -> Div {
        let books = match self.services.library() {
            Ok(lib) => lib.list(),
            Err(e) => return column().child(small(cx, e)),
        };
        if let Some(browser) = &self.browser
            && let Some(info) = books.iter().find(|i| i.book == browser.book)
        {
            return self.browse(browser, info, cx);
        }
        let remaining = CATALOG
            .into_iter()
            .filter(|b| !books.iter().any(|i| i.book == *b))
            .collect::<Vec<_>>();
        let mut list = well(cx);
        for (i, info) in books.iter().enumerate() {
            if i > 0 {
                list = list.child(rule(cx))
            }
            list = list.child(self.book_row(info, cx));
        }
        let mut shelf = column()
            .gap_2()
            .child(
                row()
                    .justify_between()
                    .child(heading("已安装"))
                    .child(small(
                        cx,
                        format!("已启用 {} 部", books.iter().filter(|i| i.enabled).count()),
                    )),
            )
            .child(list);
        let sources = self.services.personal_sources();
        let personal = |book| sources.ok().and_then(|s| s.get(book));
        if let Err(e) = sources {
            shelf = shelf.child(small(cx, e).text_color(rgb(palette(cx).danger)));
        }
        for (supplement, title, hint) in [
            (false, "常用词典", "下载后可离线查询"),
            (true, "补充资料", "社区学习词表与历史版本"),
        ] {
            if supplement {
                shelf = shelf
                    .child(
                        row()
                            .mt_2()
                            .justify_between()
                            .flex_wrap()
                            .child(heading("自备词典"))
                            .child(small(cx, "仅在本机导入")),
                    )
                    .child(small(
                        cx,
                        "请使用已获授权的词典文件。同名 MDD 可提供词条插图。",
                    ))
                    .child(well(cx).child(self.import_row(Book::UserDictionary, cx)));
            }
            let mut items = well(cx);
            let mut sources = row().flex_wrap().child(small(cx, "来源"));
            let mut has_credit = false;
            let mut learning = false;
            let mut empty = true;
            for &b in &remaining {
                if (b.learning() || b == Book::Webster) != supplement {
                    continue;
                }
                if !empty {
                    items = items.child(rule(cx));
                }
                empty = false;
                items = items.child(self.store_row(b, personal(b), cx));
                if b.source().is_some() && (!b.learning() || !learning) {
                    sources = sources.child(credit(cx, b));
                    has_credit = true;
                }
                learning |= b.learning();
            }
            if !empty {
                shelf = shelf
                    .child(
                        row()
                            .mt_2()
                            .justify_between()
                            .flex_wrap()
                            .child(heading(title))
                            .child(small(cx, hint)),
                    )
                    .child(items)
                    .when(has_credit, |v| v.child(sources))
                    .when(learning, |v| {
                        v.child(small(cx, "社区学习词表仅供非商业使用，已转换为本机索引。"))
                    });
            }
        }
        shelf
    }
    fn browse(&self, b: &Browser, info: &Info, cx: &Context<Self>) -> Div {
        let c = palette(cx);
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
                    .child(small(cx, format!("{} 个词条", count(info.count))))
                    .child(credit(cx, b.book)),
            )
            .when(b.book.source().is_some(), |v| {
                v.child(small(cx, b.book.description()))
            })
            .when(b.book.learning(), |v| {
                v.child(small(cx, "仅供非商业使用，原始数据已转换为词条索引。"))
            })
            .child(
                row()
                    .bg(rgb(c.soft))
                    .rounded(px(10.))
                    .h(px(38.))
                    .px_3()
                    .child(icon(Glyph::Search, 18., c.muted))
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
            Err(e) => return body.child(small(cx, e)),
        };
        let mut items = well(cx);
        let shown = rows.len().min(PAGE);
        if shown == 0 {
            items = items.child(small(cx, "没有匹配的词条，试试更短的前缀。").p_4());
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
                        small(cx, details)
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
                    .hover(move |v| v.bg(rgb(c.soft)))
                    .when(selected, |v| v.bg(rgb(c.tint)))
                    .child(summary.flex_1().min_w_0())
                    .child(icon(
                        if selected { Glyph::Down } else { Glyph::Right },
                        14.,
                        c.muted,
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
                        move |p, _, cx| {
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
                                    p.flash("已移除词典", cx)
                                }
                                Err(e) => p.flash(e, cx),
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
                    v.child(small(
                        cx,
                        format!("{} – {}", b.offset + 1, b.offset + shown),
                    ))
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
