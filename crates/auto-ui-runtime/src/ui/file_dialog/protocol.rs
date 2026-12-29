#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub(crate) enum Command {
    Open { config: DialogConfig },
    Navigate { path: String },
    Input { value: String },
    Up,
    Refresh,
    Name { value: String },
    Filter { id: String },
    Hidden { value: bool },
    Toggle { id: String },
    Enter { id: String },
    Clear,
    Page { index: usize },
    Confirm,
    Cancel,
    SaveName { value: String },
    SelectCurrent,
    ConfirmOverwrite,
    OverwriteBack,
    RequestClose,
}

pub(crate) fn parse_command(text: &str) -> Result<Command, serde_json::Error> {
    serde_json::from_str(text)
}

pub(crate) fn apply_command(model: &mut DialogModel, command: Command) {
    match command {
        Command::Open { .. } => {}
        Command::Navigate { path } => model.navigate(path),
        Command::Input { value } => model.set_path_input(value),
        Command::Up => model.up(),
        Command::Refresh => model.refresh(),
        Command::Name { value } => model.set_name_query(value),
        Command::Filter { id } => model.set_filter(&id),
        Command::Hidden { value } => model.set_show_hidden(value),
        Command::Toggle { id } => {
            model.toggle(&id);
        }
        Command::Enter { id } => {
            model.enter(&id);
        }
        Command::Clear => model.clear_selection(),
        Command::Page { index } => model.set_page(index),
        Command::Confirm => {
            model.confirm();
        }
        Command::Cancel => {
            model.cancel();
        }
        Command::SaveName { value } => model.set_save_name(value),
        Command::SelectCurrent => {
            model.select_current();
        }
        Command::ConfirmOverwrite => {
            model.confirm_overwrite();
        }
        Command::OverwriteBack => {
            model.overwrite_back();
        }
        Command::RequestClose => {
            model.request_close();
        }
    }
}

pub(crate) fn error_event(error: Failure) -> serde_json::Value {
    serde_json::json!({"kind":"error", "payload":serde_json::to_string(&error).unwrap()})
}
