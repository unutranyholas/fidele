//! Icons of files by their names, from Trees by Pierre (`icons/files/`, Apache 2.0), with its colours.

use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::*;
use std::collections::HashMap;
use std::iter::successors;
use std::sync::LazyLock;

struct FileType {
    icon: &'static [u8],
    hue: Hue,
    /// Whole names, before any ending.
    names: &'static [&'static str],
    /// What comes after a dot, which may have dots too.
    endings: &'static [&'static str],
}

#[derive(Clone, Copy)]
enum Hue {
    Gray,
    Red,
    Vermilion,
    Orange,
    Yellow,
    Green,
    Teal,
    Cyan,
    Blue,
    Indigo,
    Purple,
    Pink,
    Mauve,
}

impl Hue {
    fn color(self, theme: &Theme) -> Hsla {
        let (light, dark) = match self {
            Self::Gray => (0x0084_848a, 0x00ad_adb1),
            Self::Red => (0x00d5_2c36, 0x00ff_6762),
            Self::Vermilion => (0x00d5_512f, 0x00d5_512f),
            Self::Orange => (0x00d4_7628, 0x00ff_a359),
            Self::Yellow => (0x00d5_a910, 0x00ff_d452),
            Self::Green => (0x0019_9f43, 0x005e_cc71),
            Self::Teal => (0x0017_a5af, 0x0064_d1db),
            Self::Cyan => (0x001c_a1c7, 0x0068_cdf2),
            Self::Blue => (0x001a_85d4, 0x0069_b1ff),
            Self::Indigo => (0x0069_3acf, 0x009d_6afb),
            Self::Purple => (0x00a6_31be, 0x00d5_68ea),
            Self::Pink => (0x00d3_2a61, 0x00ff_678d),
            Self::Mauve => (0x0059_4c5b, 0x0079_697b),
        };

        rgb(if theme.is_dark() { dark } else { light }).into()
    }
}

macro_rules! file_type {
    ($icon:literal, $hue:ident, $names:expr, $endings:expr) => {
        FileType {
            icon: include_bytes!(concat!("icons/files/", $icon, ".svg")),
            hue: Hue::$hue,
            names: $names,
            endings: $endings,
        }
    };
}

static OTHER: FileType = file_type!("default", Gray, &[], &[]);

static TYPES: [FileType; 67] = [
    file_type!("agents", Gray, &["agents.md", "agents.override.md"], &[]),
    file_type!("astro", Purple, &[], &["astro"]),
    file_type!(
        "babel",
        Yellow,
        &[
            ".babelrc",
            ".babelrc.json",
            "babel.config.cjs",
            "babel.config.js",
            "babel.config.json",
            "babel.config.mjs"
        ],
        &[]
    ),
    file_type!(
        "bash",
        Green,
        &[".bash_profile", ".bashrc", ".zprofile", ".zshenv", ".zshrc"],
        &["bash", "csh", "fish", "ksh", "sh", "zsh"]
    ),
    file_type!("biome", Blue, &["biome.json", "biome.jsonc"], &[]),
    file_type!(
        "bootstrap",
        Indigo,
        &[
            "bootstrap.bundle.js",
            "bootstrap.bundle.min.js",
            "bootstrap.css",
            "bootstrap.js",
            "bootstrap.min.css",
            "bootstrap.min.js"
        ],
        &[]
    ),
    file_type!("browserslist", Yellow, &[".browserslistrc"], &[]),
    file_type!("bun", Mauve, &["bun.lock", "bun.lockb", "bunfig.toml"], &[]),
    file_type!("c", Blue, &[], &["c", "h"]),
    file_type!("claude", Orange, &["claude.md"], &[]),
    file_type!("cpp", Blue, &[], &["cc", "cpp", "cxx", "hh", "hpp", "hxx", "inl"]),
    file_type!("csharp", Purple, &[], &["cs"]),
    file_type!("css", Indigo, &[], &["css", "less", "postcss", "styl"]),
    file_type!("database", Purple, &[], &["db", "sql", "sqlite", "sqlite3"]),
    file_type!(
        "docker",
        Blue,
        &[
            ".dockerignore",
            "compose.yaml",
            "compose.yml",
            "docker-compose.override.yml",
            "docker-compose.yaml",
            "docker-compose.yml",
            "dockerfile"
        ],
        &[]
    ),
    file_type!("drizzle", Green, &["drizzle.config.js", "drizzle.config.ts"], &[]),
    file_type!("elixir", Purple, &["mix.lock"], &["ex", "exs"]),
    file_type!(
        "eslint",
        Indigo,
        &[
            ".eslintignore",
            ".eslintrc",
            ".eslintrc.cjs",
            ".eslintrc.js",
            ".eslintrc.json",
            ".eslintrc.yaml",
            ".eslintrc.yml",
            "eslint.config.cjs",
            "eslint.config.js",
            "eslint.config.mjs",
            "eslint.config.mts",
            "eslint.config.ts"
        ],
        &[]
    ),
    file_type!("font", Gray, &[], &["eot", "otf", "ttf", "woff", "woff2"]),
    file_type!("git", Vermilion, &[".gitattributes", ".gitignore", ".gitkeep", ".gitmodules"], &[]),
    file_type!("go", Cyan, &[], &["go"]),
    file_type!("graphql", Pink, &[], &["gql", "graphql"]),
    file_type!("html", Orange, &[], &["htm", "html", "xhtml"]),
    file_type!(
        "image",
        Pink,
        &[],
        &["avif", "bmp", "gif", "icns", "ico", "jpeg", "jpg", "png", "tif", "tiff", "webp"]
    ),
    file_type!("javascript", Yellow, &[], &["cjs", "js", "mjs"]),
    file_type!("javascript-test", Red, &[], &["spec.js", "spec.jsx", "test.js", "test.jsx"]),
    file_type!("json", Orange, &[], &["json", "json5", "jsonc", "jsonl"]),
    file_type!("kotlin", Pink, &[], &["kt", "kts"]),
    file_type!("markdown", Green, &["readme.md"], &["markdown", "md", "mdx", "mdx.tsx"]),
    file_type!("mcp", Teal, &[], &["mcp"]),
    file_type!(
        "mise",
        Purple,
        &[".mise.local.toml", ".mise.toml", "mise.local.lock", "mise.local.toml", "mise.lock", "mise.toml"],
        &[]
    ),
    file_type!(
        "nextjs",
        Gray,
        &["next.config.js", "next.config.mjs", "next.config.mts", "next.config.ts"],
        &[]
    ),
    file_type!("npm", Red, &[".npmignore", ".npmrc", "package-lock.json", "package.json"], &[]),
    file_type!(
        "nuxt",
        Green,
        &["nuxt.config.js", "nuxt.config.mjs", "nuxt.config.mts", "nuxt.config.ts"],
        &[]
    ),
    file_type!("objc", Vermilion, &[], &["m", "mm"]),
    file_type!(
        "oxc",
        Cyan,
        &[
            ".oxfmtrc.json",
            ".oxfmtrc.jsonc",
            ".oxlintrc.json",
            ".oxlintrc.jsonc",
            "oxfmt.config.mts",
            "oxfmt.config.ts",
            "oxlint.config.mts",
            "oxlint.config.ts"
        ],
        &[]
    ),
    file_type!(
        "pnpm",
        Orange,
        &[
            "pnpm-lock.yaml",
            "pnpm-lock.yml",
            "pnpm-workspace.yaml",
            "pnpm-workspace.yml",
            "pnpmfile.cjs",
            "pnpmfile.js"
        ],
        &[]
    ),
    file_type!(
        "postcss",
        Red,
        &[
            ".postcssrc",
            ".postcssrc.json",
            ".postcssrc.yaml",
            ".postcssrc.yml",
            "postcss.config.cjs",
            "postcss.config.js",
            "postcss.config.mjs",
            "postcss.config.ts"
        ],
        &[]
    ),
    file_type!(
        "prettier",
        Teal,
        &[
            ".prettierignore",
            ".prettierrc",
            ".prettierrc.cjs",
            ".prettierrc.js",
            ".prettierrc.json",
            ".prettierrc.mjs",
            ".prettierrc.toml",
            ".prettierrc.yaml",
            ".prettierrc.yml",
            "prettier.config.cjs",
            "prettier.config.js",
            "prettier.config.mjs"
        ],
        &[]
    ),
    file_type!(
        "prisma",
        Cyan,
        &[
            "prisma.config.cjs",
            "prisma.config.cts",
            "prisma.config.js",
            "prisma.config.mjs",
            "prisma.config.mts",
            "prisma.config.ts"
        ],
        &["prisma"]
    ),
    file_type!("python", Blue, &[], &["py", "pyi", "pyw", "pyx"]),
    file_type!("react", Cyan, &[], &["jsx", "tsx"]),
    file_type!(
        "rolldown",
        Vermilion,
        &[
            "rolldown.config.cjs",
            "rolldown.config.cts",
            "rolldown.config.js",
            "rolldown.config.mjs",
            "rolldown.config.mts",
            "rolldown.config.ts"
        ],
        &[]
    ),
    file_type!("ruby", Red, &["gemfile", "rakefile"], &["erb", "gemspec", "rake", "rb"]),
    file_type!("rust", Orange, &[], &["rs"]),
    file_type!("sass", Pink, &[], &["sass", "scss"]),
    file_type!(
        "stylelint",
        Gray,
        &[
            ".stylelintignore",
            ".stylelintrc",
            ".stylelintrc.cjs",
            ".stylelintrc.js",
            ".stylelintrc.json",
            ".stylelintrc.mjs",
            ".stylelintrc.yaml",
            ".stylelintrc.yml",
            "stylelint.config.cjs",
            "stylelint.config.js",
            "stylelint.config.mjs"
        ],
        &[]
    ),
    file_type!("svelte", Red, &[], &["svelte"]),
    file_type!("svg", Orange, &[], &["svg"]),
    file_type!(
        "svgo",
        Green,
        &["svgo.config.cjs", "svgo.config.js", "svgo.config.mjs", "svgo.config.ts"],
        &[]
    ),
    file_type!("swift", Orange, &[], &["swift"]),
    file_type!("table", Teal, &[], &["csv", "ods", "tsv", "xls", "xlsx"]),
    file_type!(
        "tailwind",
        Cyan,
        &["tailwind.config.cjs", "tailwind.config.js", "tailwind.config.mjs", "tailwind.config.ts"],
        &[]
    ),
    file_type!("terraform", Indigo, &[".terraform.lock.hcl"], &["tf", "tfstate", "tfvars"]),
    file_type!(
        "text",
        Gray,
        &[],
        &[
            "authors",
            "cfg",
            "changelog",
            "conf",
            "contributors",
            "editorconfig",
            "env",
            "env.development",
            "env.local",
            "env.production",
            "ini",
            "license",
            "log",
            "rst",
            "rtf",
            "txt"
        ]
    ),
    file_type!("typescript", Blue, &[], &["cts", "mts", "ts"]),
    file_type!("typescript-test", Red, &[], &["spec.ts", "spec.tsx", "test.ts", "test.tsx"]),
    file_type!("vercel", Gray, &[".vercelignore", "vercel.json", "vercel.toml", "vercel.ts"], &[]),
    file_type!(
        "vite",
        Purple,
        &["vite.config.js", "vite.config.mjs", "vite.config.mts", "vite.config.ts"],
        &[]
    ),
    file_type!(
        "vitest",
        Green,
        &[
            "vitest.config.cjs",
            "vitest.config.cts",
            "vitest.config.js",
            "vitest.config.mjs",
            "vitest.config.mts",
            "vitest.config.ts",
            "vitest.workspace.js",
            "vitest.workspace.mjs",
            "vitest.workspace.mts",
            "vitest.workspace.ts"
        ],
        &[]
    ),
    file_type!("vscode", Blue, &[], &["code-workspace"]),
    file_type!("vue", Green, &[], &["vue"]),
    file_type!("wasm", Indigo, &[], &["wasm", "wast", "wat"]),
    file_type!(
        "webpack",
        Blue,
        &[
            "webpack.config.babel.js",
            "webpack.config.cjs",
            "webpack.config.js",
            "webpack.config.mjs",
            "webpack.config.ts"
        ],
        &[]
    ),
    file_type!("yml", Red, &[], &["yaml", "yml"]),
    file_type!("zig", Orange, &[], &["zig"]),
    file_type!("zip", Orange, &[], &["7z", "bz2", "gz", "jar", "rar", "tar", "tgz", "war", "xz", "zip"]),
];

static BY_NAME: LazyLock<HashMap<&str, &FileType>> = LazyLock::new(|| by(|each| each.names));
static BY_ENDING: LazyLock<HashMap<&str, &FileType>> = LazyLock::new(|| by(|each| each.endings));

fn by(keys: impl Fn(&FileType) -> &'static [&'static str]) -> HashMap<&'static str, &'static FileType> {
    TYPES.iter().flat_map(|each| keys(each).iter().map(move |key| (*key, each))).collect()
}

fn after_dot(name: &str) -> Option<&str> {
    name.split_once('.').map(|(_, ending)| ending)
}

/// By the whole name, else by the longest ending that is known.
fn type_of(name: &str) -> &'static FileType {
    let name = name.to_lowercase();
    let mut endings = successors(after_dot(&name), |ending| after_dot(ending));
    let by_ending = || endings.find_map(|ending| BY_ENDING.get(ending).copied());
    BY_NAME.get(name.as_str()).copied().or_else(by_ending).unwrap_or(&OTHER)
}

pub fn file_icon(name: &str, side: Pixels, cx: &App) -> Svg {
    let FileType { icon, hue, .. } = type_of(name);
    super::icon(icon, side, hue.color(cx.theme()))
}

#[cfg(test)]
mod tests {
    use super::type_of;

    #[track_caller]
    fn assert_same_icon(name: &str, other: &str) {
        assert!(std::ptr::eq(type_of(name), type_of(other)), "{name} and {other}");
    }

    #[test]
    fn a_whole_name_goes_before_an_ending() {
        assert_same_icon("Vite.config.ts", "vite.config.js");
        assert!(!std::ptr::eq(type_of("vite.config.ts"), type_of("other.config.ts")));
    }

    #[test]
    fn the_longest_ending_is_taken() {
        assert_same_icon("month.view.test.tsx", "a.spec.ts");
        assert_same_icon("month.view.tsx", "a.jsx");
    }
}
