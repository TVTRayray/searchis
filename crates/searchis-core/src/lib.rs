//! Searchis 领域核心：模型、存储、检索、模板、备份与格式转换。
//!
//! 不依赖任何 UI 或平台库；平台能力经 [`ports`] 中的 trait 注入。

pub mod backup;
pub mod desktop;
pub mod error;
pub mod format_copy;
pub mod logging;
pub mod model;
pub mod paths;
pub mod ports;
pub mod search_index;
pub mod service;
pub mod storage;
pub mod templates;
pub mod validation;
