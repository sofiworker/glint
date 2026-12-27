# Glint references · 项目参考资料

[Project standards](../development/README.md) · [Glint 开发规范目录](../zh-CN/development/README.md) · [文档目录](../README.md)

[Desktop design references](design.md) · [桌面设计资料与建议（英文）](design.md)

[Offline Git references](git/README.md) · [Git 离线资料（英文）](git/README.md)

## Rust reference copies · Rust 规范原文

These copies retain their upstream licenses. They are reference material for contributors. Only rules adopted in Glint's development standards apply to the project.

这里保存可离线检索的上游资料。文档沿用各自的上游许可。Glint 的工程规则由项目规范明确选取，阅读上游示例时应结合本项目的目标和依赖。

| Local copy · 本地内容 | Source · 来源 | License · 许可 |
| --- | --- | --- |
| [Microsoft Pragmatic Rust Guidelines](microsoft/guidelines.md) | [官方合并版](https://microsoft.github.io/rust-guidelines/agents/all.txt)，文件标记生成日期为 2026-11-30 | [MIT](microsoft/LICENSE.md) · [许可来源](https://github.com/microsoft/rust-guidelines/blob/28f83063c12243ff21247bf19f7d746328b5c293/LICENSE.md) |
| [Rust API Guidelines Checklist](rust-api/checklist.md) | [rust-lang/api-guidelines @ 97a0969](https://github.com/rust-lang/api-guidelines/blob/97a0969cb07fe4cabb0eed8a56234053f47d83dc/src/checklist.md)，保留全部 54 条，将详解链接指向官网，移除已失效且未被引用的 `C-HTML-ROOT` 链接定义 | [MIT](rust-api/LICENSE-MIT) OR [Apache-2.0](rust-api/LICENSE-APACHE) |

## How to look up a rule · 如何查证

从仓库根目录按规则编号搜索。微软合并版含规则正文，Rust API 清单含摘要及在线详解链接。

```sh
rg -n -C 3 "M-MEM-REUSE|C-NEWTYPE" docs/references
```

The Microsoft Markdown edition retains all 90 rules. It adapts heading anchors, rationale formatting, and cross-references for GitHub. The five figures link to the upstream repository. The hash below identifies the original download.

微软 Markdown 版保留全部 90 条规则，调整了标题锚点、说明格式和交叉链接，五处插图链接到上游仓库。原始下载文件的 SHA-256 为 `A21A5DF273FDB921FF9ECEDB94ADADE529D044A1253A14824D7CDE21D62A0DE2`，按原始下载字节计算。更新快照时对照原始版本、许可及规则编号，记录变化，再单独评估是否调整项目规范。

## Primary references · 其他权威资料

- [Rust Style Guide](https://doc.rust-lang.org/style-guide/) · [Edition 2024 与 rustfmt](https://doc.rust-lang.org/edition-guide/rust-2024/rustfmt-style-edition.html)
- [Cargo Workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html) · [Clippy lint groups](https://doc.rust-lang.org/clippy/lints.html) · [Rust diagnostics](https://doc.rust-lang.org/reference/attributes/diagnostics.html)
- [Rust Reference 安全边界](https://doc.rust-lang.org/reference/behavior-considered-undefined.html) · [Rustonomicon FFI](https://doc.rust-lang.org/nomicon/ffi.html) · [标准库安全注释约定](https://std-dev-guide.rust-lang.org/policy/safety-comments.html)
- [Rustdoc](https://doc.rust-lang.org/rustdoc/how-to-write-documentation.html) · [Rust 测试组织](https://doc.rust-lang.org/book/ch11-03-test-organization.html) · [Cargo test](https://doc.rust-lang.org/cargo/commands/cargo-test.html)
