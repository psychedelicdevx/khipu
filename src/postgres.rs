#[cfg(not(target_arch = "wasm32"))]
mod connection;

#[cfg(not(target_arch = "wasm32"))]
mod messages;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
mod types;
