//! Kinds of syntax nodes, by the numbers TypeScript gives them, and which child of each is which. A new version of
//! TypeScript can move both: a test compares them with the package.

macro_rules! kinds {
    ($($kind:ident = $number:literal [$($slot:literal $part:ident),*],)*) => {
        /// The kinds that are asked about, those with a name among them.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Kind {
            $($kind,)*
            Other,
        }

        impl Kind {
            pub fn numbered(number: u32) -> Self {
                match number {
                    $($number => Self::$kind,)*
                    _ => Self::Other,
                }
            }

            /// Which of the node's possible children the part is.
            pub fn slot_of(self, part: Part) -> Option<u32> {
                match self {
                    $(Self::$kind => match part {
                        $(Part::$part => Some($slot),)*
                        _ => None,
                    },)*
                    Self::Other => None,
                }
            }
        }

        #[cfg(test)]
        const KINDS: &[(&str, u32, &[(usize, &str)])] =
            &[$((stringify!($kind), $number, &[$(($slot, stringify!($part))),*]),)*];
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    DeclarationList,
    Declarations,
    Elements,
    Expression,
    Modifiers,
    Name,
    Statements,
}

kinds! {
    EndOfFile = 1 [],
    Identifier = 79 [],
    DefaultKeyword = 89 [],
    TypeParameter = 169 [1 Name, 3 Expression],
    Parameter = 170 [2 Name],
    PropertySignature = 172 [1 Name],
    PropertyDeclaration = 173 [1 Name],
    MethodSignature = 174 [1 Name],
    MethodDeclaration = 175 [2 Name],
    GetAccessor = 178 [1 Name],
    SetAccessor = 179 [1 Name],
    NamedTupleMember = 203 [1 Name],
    ObjectBindingPattern = 207 [0 Elements],
    ArrayBindingPattern = 208 [0 Elements],
    BindingElement = 209 [2 Name],
    ArrayLiteralExpression = 210 [0 Elements],
    PropertyAccessExpression = 212 [0 Expression, 2 Name],
    CallExpression = 214 [0 Expression],
    ParenthesizedExpression = 218 [0 Expression],
    FunctionExpression = 219 [2 Name],
    ClassExpression = 232 [1 Name],
    AsExpression = 235 [0 Expression],
    NonNullExpression = 236 [0 Expression],
    MetaProperty = 237 [0 Name],
    SatisfiesExpression = 239 [0 Expression],
    Block = 242 [0 Statements],
    VariableStatement = 244 [1 DeclarationList],
    ReturnStatement = 254 [0 Expression],
    VariableDeclaration = 261 [0 Name],
    VariableDeclarationList = 262 [0 Declarations],
    FunctionDeclaration = 263 [0 Modifiers, 2 Name],
    ClassDeclaration = 264 [0 Modifiers, 1 Name],
    InterfaceDeclaration = 265 [1 Name],
    TypeAliasDeclaration = 266 [1 Name],
    EnumDeclaration = 267 [1 Name],
    ModuleDeclaration = 268 [1 Name],
    NamespaceExportDeclaration = 271 [1 Name],
    ImportEqualsDeclaration = 272 [1 Name],
    ImportDeclaration = 273 [],
    ImportClause = 274 [0 Name],
    NamespaceImport = 275 [0 Name],
    ImportSpecifier = 277 [1 Name],
    ExportAssignment = 278 [2 Expression],
    ExportDeclaration = 279 [],
    NamespaceExport = 281 [0 Name],
    ExportSpecifier = 282 [1 Name],
    JsxClosingElement = 288 [],
    JsxAttribute = 292 [0 Name],
    JsxSpreadAttribute = 294 [0 Expression],
    JsxExpression = 295 [1 Expression],
    JsxNamespacedName = 296 [1 Name],
    ImportAttribute = 302 [0 Name],
    PropertyAssignment = 303 [1 Name],
    ShorthandPropertyAssignment = 304 [1 Name],
    SpreadAssignment = 305 [0 Expression],
    EnumMember = 306 [0 Name],
    SourceFile = 307 [0 Statements],
    JSDocNameReference = 309 [0 Name],
    JSDoc = 315 [],
    JSDocLink = 319 [0 Name],
    JSDocLinkCode = 320 [0 Name],
    JSDocLinkPlain = 321 [0 Name],
    JSDocCallbackTag = 331 [2 Name],
    JSDocParameterTag = 333 [1 Name],
    JSDocTypedefTag = 338 [2 Name],
    JSDocPropertyTag = 340 [1 Name],
    JSTypeAliasDeclaration = 345 [1 Name],
}

#[cfg(test)]
mod tests {
    use super::KINDS;
    use crate::typescript::fixture::package;
    use anyhow::Context as _;
    use regex::Regex;

    #[test]
    fn numbers_and_slots_are_those_of_the_installed_typescript() -> anyhow::Result<()> {
        let kinds = std::fs::read_to_string(package().join("enums/syntaxKind.js"))?;
        let children = std::fs::read_to_string(package().join("dist/api/node/protocol.generated.js"))?;

        for (kind, number, parts) in KINDS {
            assert!(kinds.contains(&format!("SyntaxKind[\"{kind}\"] = {number}]")), "{kind} = {number}");

            if parts.is_empty() {
                continue;
            }

            let listed = Regex::new(&format!(r"SyntaxKind\.{kind}\]: \[(.*)\]"))?;
            let listed = listed.captures(&children).with_context(|| format!("{kind} has no children"))?;

            let listed: Vec<_> =
                listed[1].split(", ").map(|name| name.trim_matches('"').to_lowercase()).collect();

            for (slot, part) in *parts {
                assert_eq!(listed.get(*slot), Some(&part.to_lowercase()), "{kind}");
            }
        }

        Ok(())
    }
}
