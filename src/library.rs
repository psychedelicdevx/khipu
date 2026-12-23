use crate::value::Native;

pub fn natives() -> impl Iterator<Item = &'static Native> {
    crate::value::NATIVES
        .iter()
        .chain(&crate::stdlib::NATIVES)
        .chain(&crate::http::NATIVES)
        .chain(&crate::db::NATIVES)
        .chain(&crate::log::NATIVES)
        .chain(&crate::metrics::NATIVES)
        .chain(&crate::cookie::NATIVES)
        .chain(&crate::session::NATIVES)
        .chain(&crate::auth::NATIVES)
        .chain(&crate::jwt::NATIVES)
        .chain(&crate::limit::NATIVES)
}
