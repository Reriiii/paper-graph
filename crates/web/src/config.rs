//! Loads local server settings and provider credentials at startup.

use std::{
    ffi::OsString,
    fmt,
    fs::{self, File},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

use directories::ProjectDirs;
use domain::settings::{Settings, SettingsError};
use serde::Deserialize;
use thiserror::Error;
use toml::{Table, de::DeTable};

const CONFIG_FILE: &str = "paper-graph.toml";
const DATA_DIR_VAR: &str = "PAPER_GRAPH_DATA_DIR";
const NVIDIA_KEY_VAR: &str = "NVIDIA_API_KEY";
const COHERE_KEY_VAR: &str = "COHERE_API_KEY";
const OPENAI_KEY_VAR: &str = "OPENAI_API_KEY";
const OPENALEX_KEY_VAR: &str = "OPENALEX_API_KEY";
const CHAT_ENV: [&str; 9] = [
    "GOOGLE_API_KEY",
    "GROQ_API_KEY",
    "OPENROUTER_API_KEY",
    "KAGGLE_INFERENCE_KEY",
    "KAGGLE_CHAT_URL",
    "KAGGLE_VISION_URL",
    "KAGGLE_VISION_MODEL",
    "KAGGLE_EMBED_URL",
    "KAGGLE_RERANK_URL",
];

const DEFAULT_CONFIG: &str = r#"# Local settings for paper-graph.
# Configure provider API keys in the environment or a .env file in the working directory.

[server]
port = 7878 # The HTTP server listens on 127.0.0.1.

[models]
provider = "nvidia" # NVIDIA_API_KEY. Use "llama_cpp" to keep documents local.
nvidia_model = "super" # Or "ultra" for Nemotron 3 Ultra.
# free_only = true # Confirm free NVIDIA, Google and Groq plans before enabling.
# Opt in to Cloudflare indexing (including existing papers) and Cohere reranking.
# Requires a signed-in cf CLI and COHERE_API_KEY.
bge_cohere = false
# The answer, utility and embedding aliases below apply only to "openai".
local_port = 8080
local_model = "qwen2.5-7b-instruct-q4-k-m"
# local_embedding_port = 8081 # Start the local Qwen3-Embedding server to enable hybrid retrieval.
local_embedding_model = "qwen3-embedding-0.6b-q8"
# local_vision_port = 8082 # Optional local image verification.
local_vision_model = "qwen3-vl-2b-instruct-q4-k-m"
answer_model = "gpt-6-luna"
utility_model = "gpt-6-luna"
embedding_model = "text-embedding-3-small"
embedding_dimensions = 512

[prices] # USD per million tokens. Include a price for each configured model.
"gpt-6-luna" = { input = 0.10, output = 0.50 }
"text-embedding-3-small" = { input = 0.02, output = 0.0 }

[budget]
monthly_limit_usd = 10.0 # Set to 0 to disable the limit.

[scholarly]
crossref_mailto = "" # Optional contact email for Crossref's polite pool.

[ingest]
# ocr_model_dir = "C:/path/to/ocr-v4" # Optional. Requires the ocr build feature.
max_file_mb = 50
max_pages = 500
extract_timeout_secs = 120
concurrent_jobs = 2

[retrieval]
passages_per_answer = 10
refusal_threshold = 0.30

[graph]
similar_top_k = 5
default_similarity_threshold = 0.55
assisted_chat = false # Opt in to graph-assisted Chat retrieval.
"#;

/// Validated settings and startup information for the server.
#[derive(Debug)]
pub struct LoadedConfig {
    /// Validated application settings.
    pub settings: Settings,
    /// Root directory for application data.
    pub data_dir: PathBuf,
    /// Path to the settings file inside the data directory.
    pub config_path: PathBuf,
    /// Startup diagnostics for unknown settings or malformed `.env` lines.
    pub warnings: Vec<String>,
    /// Provider credentials for server-side clients.
    pub secrets: Secrets,
}

/// Server-side provider credentials with redacted diagnostic output.
#[derive(Default)]
pub struct Secrets {
    pub chat: std::collections::BTreeMap<String, String>,
    cohere_api_key: Option<String>,
    nvidia_api_key: Option<String>,
    openai_api_key: Option<String>,
    openalex_api_key: Option<String>,
}

impl Secrets {
    pub fn cohere_api_key(&self) -> Option<&str> {
        self.cohere_api_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
    }

    /// Only the active backend may receive this credential.
    pub fn model_key(&self, models: &domain::settings::ModelSettings) -> Option<&str> {
        use domain::settings::ModelProvider;
        match models.provider {
            ModelProvider::Nvidia => self.nvidia_api_key.as_deref(),
            ModelProvider::OpenAi => self.openai_api_key(),
            ModelProvider::LlamaCpp => None,
        }
        .map(str::trim)
        .filter(|s| !s.is_empty())
    }

    /// Returns the OpenAI credential, if configured.
    #[must_use]
    pub fn openai_api_key(&self) -> Option<&str> {
        self.openai_api_key.as_deref()
    }

    /// Returns the OpenAlex credential, if configured.
    #[must_use]
    pub fn openalex_api_key(&self) -> Option<&str> {
        self.openalex_api_key.as_deref()
    }
}

impl fmt::Debug for Secrets {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = |key: Option<&str>| if key.is_some() { "<set>" } else { "<unset>" };
        formatter
            .debug_struct("Secrets")
            .field("openai_api_key", &status(self.openai_api_key()))
            .field("openalex_api_key", &status(self.openalex_api_key()))
            .finish()
    }
}

/// A failure to resolve, read, or validate the local configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// No override or OS data directory was available.
    #[error("could not resolve the data directory (set --data-dir or PAPER_GRAPH_DATA_DIR)")]
    NoDataDir,
    /// A configuration-related file operation failed.
    #[error("could not access {}: {source}", path.display())]
    Io {
        /// Path involved in the operation.
        path: PathBuf,
        /// Underlying filesystem error.
        source: io::Error,
    },
    /// The TOML syntax or a setting's TOML type was invalid.
    #[error("invalid TOML in {} at line {line}, column {column}", path.display())]
    Toml {
        /// Path to the input file.
        path: PathBuf,
        /// One-based line of the failure.
        line: usize,
        /// One-based column of the failure.
        column: usize,
    },
    /// The typed settings could not be represented as a TOML key tree.
    #[error("could not inspect the configuration keys")]
    SettingsSchema,
    /// One or more settings failed startup validation.
    #[error("invalid settings: {}", validation_keys(.0))]
    Validation(Vec<SettingsError>),
}

fn validation_keys(errors: &[SettingsError]) -> String {
    errors
        .iter()
        .map(|error| error.key.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Loads configuration using the parsed `--data-dir` argument and the process environment.
///
/// Creates the data directory and a commented default TOML file on first run. Credentials
/// come from the process environment or `.env` in the working directory.
///
/// # Errors
///
/// Returns [`ConfigError`] if the data directory cannot be resolved, a file operation fails,
/// or the TOML cannot be decoded and validated.
pub fn load(data_dir_arg: Option<PathBuf>) -> Result<LoadedConfig, ConfigError> {
    load_with(data_dir_arg, &|key| std::env::var_os(key), Path::new("."))
}

fn load_with(
    data_dir_arg: Option<PathBuf>,
    env: &dyn Fn(&str) -> Option<OsString>,
    working_dir: &Path,
) -> Result<LoadedConfig, ConfigError> {
    let data_dir = resolve_data_dir(data_dir_arg, env, os_data_dir)?;
    fs::create_dir_all(&data_dir).map_err(|source| io_error(&data_dir, source))?;
    let config_path = data_dir.join(CONFIG_FILE);
    let content = read_or_create_config(&config_path)?;

    let parse_error = |error: toml::de::Error| toml_error(&config_path, &content, &error);
    let document = DeTable::parse(&content).map_err(parse_error)?;
    let settings = Settings::deserialize(toml::de::Deserializer::from(document.clone()))
        .map_err(parse_error)?;
    settings.validate().map_err(ConfigError::Validation)?;

    // Re-encoding the typed settings yields exactly the recognized keys, including custom
    // model names in `prices`, without hard-coding a second schema.
    let known = Table::try_from(&settings).map_err(|_| ConfigError::SettingsSchema)?;
    let mut warnings = Vec::new();
    warn_unknown_keys(document.get_ref(), &known, "", &mut warnings);
    let mut secrets = load_secrets(env, &working_dir.join(".env"), &mut warnings)?;
    if settings.models.free_only {
        secrets.chat.retain(|name, _| {
            matches!(
                name.as_str(),
                "GOOGLE_API_KEY" | "GROQ_API_KEY" | "OPENROUTER_API_KEY"
            )
        });
        secrets.cohere_api_key = None;
        secrets.openai_api_key = None;
    }
    if settings.models.uses_bge() && secrets.cohere_api_key().is_none() {
        warnings.push("COHERE_API_KEY is missing. Cohere reranking is unavailable.".into());
    }

    Ok(LoadedConfig {
        settings,
        data_dir,
        config_path,
        warnings,
        secrets,
    })
}

fn resolve_data_dir(
    arg: Option<PathBuf>,
    env: &dyn Fn(&str) -> Option<OsString>,
    default: impl FnOnce() -> Option<PathBuf>,
) -> Result<PathBuf, ConfigError> {
    arg.or_else(|| {
        env(DATA_DIR_VAR)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    })
    .or_else(default)
    .ok_or(ConfigError::NoDataDir)
}

fn os_data_dir() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("", "", "paper-graph")?;
    #[cfg(windows)]
    // ProjectDirs appends `data` on Windows. The contract uses the roaming app directory itself.
    let path = dirs.data_dir().parent()?;
    #[cfg(not(windows))]
    let path = dirs.data_dir();
    Some(path.to_path_buf())
}

fn read_or_create_config(path: &Path) -> Result<String, ConfigError> {
    match read_config(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        result => return result.map_err(|source| io_error(path, source)),
    }

    // An empty document selects the legacy provider. Publish only the complete
    // template, without replacing a file created by another startup.
    let parent = path.parent().ok_or(ConfigError::NoDataDir)?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| io_error(path, e))?;
    file.write_all(DEFAULT_CONFIG.as_bytes())
        .map_err(|e| io_error(path, e))?;
    match file.persist_noclobber(path) {
        Ok(_) => Ok(DEFAULT_CONFIG.to_owned()),
        Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
            read_config(path).map_err(|source| io_error(path, source))
        }
        Err(e) => Err(io_error(path, e.error)),
    }
}

fn read_config(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    file.lock_shared()?;
    let mut content = String::new();
    file.read_to_string(&mut content)?;
    Ok(content)
}

fn io_error(path: &Path, source: io::Error) -> ConfigError {
    ConfigError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn toml_error(path: &Path, content: &str, error: &toml::de::Error) -> ConfigError {
    // TOML errors can include the source text and values. Keep only the span's location.
    let offset = error.span().map_or(0, |span| span.start);
    let mut line = 1;
    let mut column = 1;
    for (_, ch) in content
        .char_indices()
        .take_while(|(index, _)| *index < offset)
    {
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    ConfigError::Toml {
        path: path.to_path_buf(),
        line,
        column,
    }
}

fn warn_unknown_keys(input: &DeTable<'_>, known: &Table, prefix: &str, warnings: &mut Vec<String>) {
    for (key, value) in input {
        let key = key.get_ref().as_ref();
        let component = if !key.is_empty()
            && key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            key.to_owned()
        } else {
            format!("{key:?}")
        };
        let path = format!("{prefix}{component}");
        match known.get(key) {
            None => warnings.push(format!("unknown configuration key {path}")),
            Some(known_value) => {
                if let (Some(table), Some(known_table)) =
                    (value.get_ref().as_table(), known_value.as_table())
                {
                    warn_unknown_keys(table, known_table, &format!("{path}."), warnings);
                }
            }
        }
    }
}

fn load_secrets(
    env: &dyn Fn(&str) -> Option<OsString>,
    dotenv_path: &Path,
    warnings: &mut Vec<String>,
) -> Result<Secrets, ConfigError> {
    let env_secret = |key| {
        env(key)
            .and_then(|value| value.into_string().ok())
            .filter(|value| !value.is_empty())
    };
    let openai_api_key = env_secret(OPENAI_KEY_VAR);
    let openalex_api_key = env_secret(OPENALEX_KEY_VAR);
    let dotenv = match fs::read_to_string(dotenv_path) {
        Ok(content) => parse_dotenv(&content, warnings),
        Err(error) if error.kind() == ErrorKind::NotFound => Secrets::default(),
        Err(source) => return Err(io_error(dotenv_path, source)),
    };
    Ok(Secrets {
        chat: CHAT_ENV
            .into_iter()
            .filter_map(|k| {
                env_secret(k)
                    .or_else(|| dotenv.chat.get(k).cloned())
                    .map(|v| (k.to_owned(), v))
            })
            .collect(),
        cohere_api_key: env_secret(COHERE_KEY_VAR).or(dotenv.cohere_api_key),
        nvidia_api_key: env_secret(NVIDIA_KEY_VAR).or(dotenv.nvidia_api_key),
        openai_api_key: openai_api_key.or(dotenv.openai_api_key),
        openalex_api_key: openalex_api_key.or(dotenv.openalex_api_key),
    })
}

fn parse_dotenv(content: &str, warnings: &mut Vec<String>) -> Secrets {
    let mut secrets = Secrets::default();
    for (index, line) in content.lines().map(str::trim).enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match dotenv_assignment(line) {
            Some((COHERE_KEY_VAR, value)) => secrets.cohere_api_key = value.map(str::to_owned),
            Some((NVIDIA_KEY_VAR, value)) => secrets.nvidia_api_key = value.map(str::to_owned),
            Some((OPENAI_KEY_VAR, value)) => secrets.openai_api_key = value.map(str::to_owned),
            Some((OPENALEX_KEY_VAR, value)) => secrets.openalex_api_key = value.map(str::to_owned),
            Some((name, Some(value))) if CHAT_ENV.contains(&name) => {
                secrets.chat.insert(name.to_owned(), value.to_owned());
            }
            Some(_) => {}
            None => warnings.push(format!("malformed .env line {}", index + 1)),
        }
    }
    secrets
}

fn dotenv_assignment(line: &str) -> Option<(&str, Option<&str>)> {
    let line = line
        .strip_prefix("export")
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map_or(line, str::trim_start);
    let (key, value) = line.split_once('=')?;
    let key = key.trim_end();
    let mut bytes = key.bytes();
    if !bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        || !bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return None;
    }

    let value = value.trim_start();
    let value = if let Some(quote @ ('\'' | '"')) = value.chars().next() {
        let (quoted, tail) = value.strip_prefix(quote)?.split_once(quote)?;
        let tail = tail.trim_start();
        if !tail.is_empty() && !tail.starts_with('#') {
            return None;
        }
        quoted
    } else {
        value
            .split_once('#')
            .map_or(value, |(value, _)| value)
            .trim_end()
    };
    Some((key, (!value.is_empty()).then_some(value)))
}

#[cfg(test)]
mod tests {
    use std::{sync::Barrier, thread};

    use super::*;

    #[test]
    fn data_dir_resolves_arg_then_env_then_default() -> Result<(), ConfigError> {
        let arg = PathBuf::from("cli");
        let env = |key: &str| (key == DATA_DIR_VAR).then(|| OsString::from("environment"));
        let default = || Some(PathBuf::from("os-default"));

        assert_eq!(resolve_data_dir(Some(arg.clone()), &env, default)?, arg);
        assert_eq!(
            resolve_data_dir(None, &env, default)?,
            Path::new("environment")
        );
        assert_eq!(
            resolve_data_dir(None, &|_| Some(OsString::new()), default)?,
            Path::new("os-default")
        );
        assert_eq!(
            resolve_data_dir(None, &|_| None, default)?,
            Path::new("os-default")
        );
        assert!(matches!(
            resolve_data_dir(None, &|_| None, || None),
            Err(ConfigError::NoDataDir)
        ));
        Ok(())
    }

    fn fresh_settings() -> Settings {
        let mut s = Settings::default();
        s.models.provider = domain::settings::ModelProvider::Nvidia;
        s.models.nvidia_model = domain::settings::NvidiaModel::Super;
        s
    }

    #[test]
    fn nvidia_super_drives_every_language_role() -> Result<(), Box<dyn std::error::Error>> {
        let s: Settings = toml::from_str("[models]\nprovider='nvidia'\nnvidia_model='super'")?;
        assert_eq!(s.models.answer(), domain::settings::NVIDIA_SUPER);
        assert_eq!(s.models.utility(), s.models.answer());
        assert_eq!(
            s.models.local_vector_model(),
            Some(domain::settings::NVIDIA_EMBED)
        );
        assert!(
            toml::from_str::<Settings>("[models]\nprovider='nvidia'\nnvidia_model='invalid'")
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn free_accounts_keep_google_key_private_and_exclude_unapproved_services()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        fs::write(
            root.path().join(CONFIG_FILE),
            "[models]\nprovider='nvidia'\nfree_only=true",
        )?;
        fs::write(
            root.path().join(".env"),
            "GOOGLE_API_KEY=private-google\nKAGGLE_INFERENCE_KEY=private-kaggle\nCOHERE_API_KEY=private-cohere",
        )?;
        let loaded = load_with(Some(root.path().to_owned()), &|_| None, root.path())?;
        assert_eq!(
            loaded
                .secrets
                .chat
                .get("GOOGLE_API_KEY")
                .map(String::as_str),
            Some("private-google")
        );
        assert_eq!(loaded.secrets.chat.len(), 1);
        assert!(loaded.secrets.cohere_api_key().is_none());
        assert!(!format!("{loaded:?}").contains("private-"));
        Ok(())
    }

    #[test]
    fn external_retrieval_keeps_reader_and_secrets_separate()
    -> Result<(), Box<dyn std::error::Error>> {
        let s: Settings =
            toml::from_str("[models]\nprovider='nvidia'\nnvidia_model='super'\nbge_cohere=true")?;
        assert_eq!(
            s.models.local_vector_model(),
            Some(domain::settings::BGE_M3)
        );
        assert_eq!(s.models.answer(), domain::settings::NVIDIA_SUPER);
        let keys = parse_dotenv(
            "COHERE_API_KEY=private-ranker\nNVIDIA_API_KEY=private-reader",
            &mut Vec::new(),
        );
        assert_eq!(keys.cohere_api_key(), Some("private-ranker"));
        assert_eq!(keys.model_key(&s.models), Some("private-reader"));
        assert!(!format!("{keys:?}").contains("private-"));
        Ok(())
    }

    #[test]
    fn nvidia_key_is_independent_and_redacted() {
        let mut warnings = Vec::new();
        let s = parse_dotenv(
            "NVIDIA_API_KEY=private-nvidia\nOPENAI_API_KEY=private-openai",
            &mut warnings,
        );
        let models = fresh_settings().models;
        assert_eq!(s.model_key(&models), Some("private-nvidia"));
        assert_eq!(
            s.model_key(&Settings::default().models),
            Some("private-openai")
        );
        assert!(!format!("{s:?}").contains("private-"));
        assert_eq!(
            parse_dotenv("OPENAI_API_KEY=other", &mut warnings).model_key(&models),
            None
        );
    }

    #[test]
    fn first_run_creates_a_commented_default_config() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let data_dir = root.path().join("new").join("data");
        let config_path = data_dir.join(CONFIG_FILE);
        let loaded = load_with(Some(data_dir.clone()), &|_| None, root.path())?;
        let saved = fs::read_to_string(&config_path)?;

        assert_eq!(loaded.data_dir, data_dir);
        assert_eq!(loaded.config_path, config_path);
        assert_eq!(loaded.settings, fresh_settings());
        assert!(loaded.warnings.is_empty());
        assert!(loaded.secrets.openai_api_key().is_none());
        assert!(loaded.secrets.openalex_api_key().is_none());
        assert!(saved.starts_with('#'));
        assert_eq!(toml::from_str::<Settings>(&saved)?, fresh_settings());

        fs::write(&config_path, "[server]\nport = 8080\n")?;
        let loaded = load_with(Some(data_dir), &|_| None, root.path())?;
        assert_eq!(loaded.settings.server.port, 8080);
        assert_eq!(fs::read_to_string(config_path)?, "[server]\nport = 8080\n");
        Ok(())
    }

    #[test]
    fn assisted_chat_is_explicitly_opt_in() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let config_path = root.path().join(CONFIG_FILE);
        for (contents, expected) in [
            ("[graph]\n", false),
            ("[graph]\nassisted_chat = false\n", false),
            ("[graph]\nassisted_chat = true\n", true),
        ] {
            fs::write(&config_path, contents)?;
            let loaded = load_with(Some(root.path().to_owned()), &|_| None, root.path())?;
            assert_eq!(loaded.settings.graph.assisted_chat, expected);
            assert!(loaded.warnings.is_empty());
        }
        Ok(())
    }

    #[test]
    fn concurrent_first_runs_both_load_defaults() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let data_dir = root.path().join("data");
        let start = Barrier::new(2);
        let load = || {
            start.wait();
            load_with(Some(data_dir.clone()), &|_| None, root.path())
        };
        let (first, second) = thread::scope(|scope| {
            let other = scope.spawn(load);
            (load(), other.join().expect("config loader thread panicked"))
        });

        assert_eq!(first?.settings, fresh_settings());
        assert_eq!(second?.settings, fresh_settings());
        assert_eq!(
            fs::read_to_string(data_dir.join(CONFIG_FILE))?,
            DEFAULT_CONFIG
        );
        Ok(())
    }

    #[test]
    fn warns_about_unknown_keys_and_accepts_custom_model_prices()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        fs::write(
            dir.path().join(CONFIG_FILE),
            r#"
unknown = true
[models]
answer_model = "custom.v2"
[prices]
"custom.v2" = { input = 0.25, output = 0.50, typo = 0.75 }
"gpt-6-luna" = { input = 0.10, output = 0.50 }
"text-embedding-3-small" = { input = 0.02, output = 0.0 }
[server]
bind = "0.0.0.0"
"unrecognized.key" = "ignored"
"#,
        )?;

        let loaded = load_with(Some(dir.path().to_owned()), &|_| None, dir.path())?;

        assert_eq!(loaded.settings.models.answer_model, "custom.v2");
        assert_eq!(loaded.settings.models.embedding_dimensions, 512);
        assert_eq!(loaded.settings.server.port, 7878);
        assert_eq!(
            loaded.warnings,
            [
                r#"unknown configuration key prices."custom.v2".typo"#,
                "unknown configuration key server.bind",
                r#"unknown configuration key server."unrecognized.key""#,
                "unknown configuration key unknown",
            ]
        );
        Ok(())
    }

    #[test]
    fn invalid_settings_report_dotted_keys() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(
            dir.path().join(CONFIG_FILE),
            "[server]\nport = 0\n[graph]\nsimilar_top_k = -1\n",
        )?;

        let error = load_with(Some(dir.path().to_owned()), &|_| None, dir.path())
            .expect_err("invalid settings must fail validation");
        assert!(
            error
                .to_string()
                .contains("server.port, graph.similar_top_k")
        );
        let ConfigError::Validation(errors) = error else {
            panic!("expected a validation error");
        };
        assert_eq!(
            errors
                .iter()
                .map(|error| error.key.as_str())
                .collect::<Vec<_>>(),
            ["server.port", "graph.similar_top_k"]
        );
        Ok(())
    }

    #[test]
    fn malformed_toml_reports_location_without_values() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(CONFIG_FILE);
        let secret = "test-secret-never-printed";

        for value in [format!("\"{secret}\""), format!("\"{secret}")] {
            fs::write(&path, format!("[server]\nport = {value}\n"))?;
            let error = load_with(Some(dir.path().to_owned()), &|_| None, dir.path())
                .expect_err("malformed TOML must fail to load");
            assert!(matches!(
                error,
                ConfigError::Toml {
                    line: 2,
                    column: 1..,
                    ..
                }
            ));
            assert!(!error.to_string().contains(secret));
            assert!(!format!("{error:?}").contains(secret));
            assert!(std::error::Error::source(&error).is_none());
        }
        Ok(())
    }

    #[test]
    fn parses_dotenv_quotes_comments_export_and_literal_values() {
        let mut warnings = Vec::new();
        let content = "# comment\n\nOPENALEX_API_KEY = literal=token # comment\nOTHER_KEY=ignored\nexport\tOPENAI_API_KEY = '  $LITERAL#token  ' # comment\nBAD LINE sensitive\nINVALID-KEY=sensitive\nOPENAI_API_KEY=\"unclosed sensitive\nOPENAI_API_KEY='sensitive' trailing\n";
        let secrets = parse_dotenv(content, &mut warnings);
        assert_eq!(secrets.openai_api_key(), Some("  $LITERAL#token  "));
        assert_eq!(secrets.openalex_api_key(), Some("literal=token"));
        assert_eq!(
            warnings,
            [
                "malformed .env line 6",
                "malformed .env line 7",
                "malformed .env line 8",
                "malformed .env line 9"
            ]
        );

        let secrets = parse_dotenv(
            "OPENAI_API_KEY=\"double # quoted\"\nOPENALEX_API_KEY=''\n",
            &mut Vec::new(),
        );
        assert_eq!(secrets.openai_api_key(), Some("double # quoted"));
        assert_eq!(secrets.openalex_api_key(), None);
    }

    #[test]
    fn reads_secrets_from_env_then_working_dir_and_redacts_diagnostics()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let data_dir = root.path().join("data");
        fs::create_dir(&data_dir)?;
        let path = data_dir.join(CONFIG_FILE);
        fs::write(&path, "OPENAI_API_KEY = 'ignored-config-secret'\n")?;
        fs::write(data_dir.join(".env"), "OPENALEX_API_KEY=wrong-dir-secret\n")?;
        let env = |key: &str| match key {
            OPENAI_KEY_VAR => Some(OsString::from("process-secret")),
            OPENALEX_KEY_VAR => Some(OsString::new()),
            _ => None,
        };

        let loaded = load_with(Some(data_dir.clone()), &env, root.path())?;
        assert_eq!(loaded.secrets.openai_api_key(), Some("process-secret"));
        assert_eq!(loaded.secrets.openalex_api_key(), None);
        assert!(format!("{:?}", loaded.secrets).contains("<unset>"));

        fs::write(
            root.path().join(".env"),
            "OPENAI_API_KEY=overridden-secret\nOPENALEX_API_KEY=dotenv-secret\nunparseable-secret\n",
        )?;
        let loaded = load_with(Some(data_dir), &env, root.path())?;

        assert_eq!(loaded.secrets.openai_api_key(), Some("process-secret"));
        assert_eq!(loaded.secrets.openalex_api_key(), Some("dotenv-secret"));
        assert_eq!(
            loaded.warnings,
            [
                "unknown configuration key OPENAI_API_KEY",
                "malformed .env line 3"
            ]
        );
        let debug = format!("{loaded:?}");
        assert!(debug.contains("<set>"));
        for secret in [
            "process-secret",
            "dotenv-secret",
            "overridden-secret",
            "unparseable-secret",
            "ignored-config-secret",
        ] {
            assert!(!debug.contains(secret));
        }
        Ok(())
    }

    #[test]
    fn filesystem_errors_include_the_path() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let data_dir = dir.path().join("not-a-directory");
        fs::write(&data_dir, "")?;
        let error = load_with(Some(data_dir.clone()), &|_| None, dir.path())
            .expect_err("the data directory must be a directory");
        assert!(matches!(error, ConfigError::Io { path, .. } if path == data_dir));
        Ok(())
    }
}
