use tokio::sync::watch;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Pick,
    Input,
    Clipboard,
    Selection,
    Region,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    EnZh,
    ZhEn,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Translate,
    WordSense,
    Explain,
}
pub struct Request {
    pub action: Action,
    pub text: String,
    pub direction: Direction,
    pub focus_word: Option<String>,
}
impl Request {
    pub fn translation(text: String, direction: Direction) -> Self {
        Self {
            text,
            direction,
            action: Action::Translate,
            focus_word: None,
        }
    }
}

#[derive(Default)]
pub struct Jobs {
    id: u64,
    cancel: Option<watch::Sender<bool>>,
}
impl Jobs {
    pub fn begin(&mut self) -> (u64, watch::Receiver<bool>) {
        self.cancel();
        self.id += 1;
        let (tx, rx) = watch::channel(false);
        self.cancel = Some(tx);
        (self.id, rx)
    }
    pub fn cancel(&mut self) {
        if let Some(tx) = self.cancel.take() {
            tx.send_replace(true);
        }
    }
    pub fn current(&self, id: u64) -> bool {
        self.id == id && self.cancel.is_some()
    }
}
impl Drop for Jobs {
    fn drop(&mut self) {
        self.cancel();
    }
}
