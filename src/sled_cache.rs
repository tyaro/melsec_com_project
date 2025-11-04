// Compatibility shim: re-export the in-memory `store` API so consumers that
// import `crate::sled_cache` continue to work although the real `sled` crate
// has been removed from dependencies.
pub use crate::store::{
    lookup_device_code_in_sled,
    open_sled_db,
    sled_list,
    sled_put,
    sled_remove,
    start_sled_watcher_async,
    SledWatcher,
};
