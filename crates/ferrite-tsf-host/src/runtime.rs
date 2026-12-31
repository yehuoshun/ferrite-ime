use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use ferrite_config::{data_dir, learning_path, Config, ConfigError};
use ferrite_core::LearningStore;

/// 加载本地配置或学习数据失败的原因。
#[derive(Debug)]
pub enum RuntimeLoadError {
    Config(ConfigError),
    Learning(io::Error),
}

impl fmt::Display for RuntimeLoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(error) => write!(formatter, "加载配置失败: {error}"),
            Self::Learning(error) => write!(formatter, "加载学习数据失败: {error}"),
        }
    }
}

impl std::error::Error for RuntimeLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Config(error) => Some(error),
            Self::Learning(error) => Some(error),
        }
    }
}

/// 从数据目录加载并交给 TSF 宿主的配置与学习数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRuntime {
    config: Config,
    learning: LearningStore,
    learning_path: PathBuf,
    load_warning: Option<String>,
}

impl HostRuntime {
    /// 严格加载 `dir` 中的 `config.conf` 与 `learning.tsv`。
    ///
    /// 文件缺失时分别得到默认配置与空学习表；文件损坏时返回错误。
    pub fn load(dir: impl AsRef<Path>) -> Result<Self, RuntimeLoadError> {
        let dir = dir.as_ref();
        let config = Config::load(dir).map_err(RuntimeLoadError::Config)?;
        let learning_file = learning_path(dir);
        let learning = LearningStore::load(&learning_file).map_err(RuntimeLoadError::Learning)?;
        Ok(Self {
            config,
            learning,
            learning_path: learning_file,
            load_warning: None,
        })
    }

    /// 加载 `dir` 中的运行时数据；配置文件损坏时回退默认配置，学习文件损坏时回退空学习表，
    /// 并把错误记录为警告，以免损坏的本地文件阻止文本服务激活或丢掉另一份正常数据。
    pub fn load_or_default(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref();
        let (config, config_error) = match Config::load(dir) {
            Ok(config) => (config, None),
            Err(error) => (Config::default(), Some(RuntimeLoadError::Config(error))),
        };
        let learning_file = learning_path(dir);
        let (learning, learning_error) = match LearningStore::load(&learning_file) {
            Ok(learning) => (learning, None),
            Err(error) => (
                LearningStore::new(),
                Some(RuntimeLoadError::Learning(error)),
            ),
        };
        let mut warnings = Vec::new();
        if let Some(error) = config_error {
            warnings.push(error.to_string());
        }
        if let Some(error) = learning_error {
            warnings.push(error.to_string());
        }
        let load_warning = (!warnings.is_empty()).then(|| warnings.join("；"));
        Self {
            config,
            learning,
            learning_path: learning_file,
            load_warning,
        }
    }

    /// 不访问文件系统，为 `dir` 构造默认运行时数据。
    pub fn default_at(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref();
        Self {
            config: Config::default(),
            learning: LearningStore::new(),
            learning_path: learning_path(dir),
            load_warning: None,
        }
    }

    /// 从 `data_dir()` 加载 Windows TSF 文本服务使用的运行时数据。
    pub fn from_default_data_dir() -> Self {
        Self::load_or_default(data_dir())
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn candidate_limit(&self) -> usize {
        self.config.candidate_count
    }

    pub fn learning(&self) -> &LearningStore {
        &self.learning
    }

    pub fn learning_path(&self) -> &Path {
        &self.learning_path
    }

    /// 回退默认值时记录的错误说明；没有发生回退时为 `None`。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }
}
