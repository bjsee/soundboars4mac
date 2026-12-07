//! Play counts: every device appends the plays it starts to its own log in the tab folder
//! ([`format`]), so syncing the folder never makes two devices write one file. A clip's count is
//! the sum over all devices' logs.

pub mod device;
pub mod format;
pub mod log;
