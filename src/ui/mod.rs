mod strings;

use iced::widget::{column, text, text_input};
use iced::{Element, Theme};

use crate::backend::link::{self, ParseError};
use strings::{Lang, Text};

#[derive(Default)]
pub struct State {
    lang: Lang,
    input: String,
}

#[derive(Debug, Clone)]
pub enum Message {
    InputChanged(String),
}

pub fn run() -> iced::Result {
    iced::application(State::default, update, view)
        .title(|state: &State| strings::text(state.lang, Text::AppTitle).to_owned())
        .theme(|_: &State| Theme::default())
        .run()
}

fn update(state: &mut State, message: Message) {
    match message {
        Message::InputChanged(input) => state.input = input,
    }
}

fn view(state: &State) -> Element<'_, Message> {
    let lang = state.lang;
    let status = match link::parse(&state.input) {
        Ok(link) => format!("{:?} / {:?} / {}", link.source, link.kind, link.id),
        Err(ParseError::Empty) => String::new(),
        Err(ParseError::Unsupported) => strings::text(lang, Text::ErrorUnsupported).to_owned(),
    };
    column![
        text_input(strings::text(lang, Text::LinkPlaceholder), &state.input)
            .on_input(Message::InputChanged),
        text(status),
    ]
    .spacing(10)
    .padding(20)
    .into()
}
