use geodesic_core::Label;
use geodesic_document::ProjectError;

pub(super) fn list(value: &lexpr::Value, context: &str) -> Result<Vec<lexpr::Value>, ProjectError> {
    value
        .to_vec()
        .ok_or_else(|| ProjectError::Invalid(format!("expected list for {context}")))
}

pub(super) fn symbol(value: &lexpr::Value) -> Result<&str, ProjectError> {
    value
        .as_symbol()
        .ok_or_else(|| ProjectError::Invalid("expected symbol".into()))
}
pub(super) fn string(value: &lexpr::Value) -> Result<&str, ProjectError> {
    value
        .as_str()
        .ok_or_else(|| ProjectError::Invalid("expected string".into()))
}
pub(super) fn integer(value: &lexpr::Value) -> Result<i64, ProjectError> {
    value
        .as_i64()
        .ok_or_else(|| ProjectError::Invalid("expected integer".into()))
}
pub(super) fn number(form: &[lexpr::Value], index: usize) -> Result<f64, ProjectError> {
    form.get(index)
        .and_then(lexpr::Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or_else(|| ProjectError::Number(index.to_string()))
}
pub(super) fn parse_label(form: &[lexpr::Value], index: usize) -> Result<Label, ProjectError> {
    let value = form
        .get(index)
        .ok_or_else(|| ProjectError::Invalid("missing label".into()))?;
    Label::parse(symbol(value)?)
        .map_err(|error| error.to_string())
        .map_err(ProjectError::Invalid)
}

pub(super) fn unknown_form(name: &str) -> ProjectError {
    ProjectError::Invalid(format!("unknown or malformed form `{name}`"))
}
