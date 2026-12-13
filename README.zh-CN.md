# Sash

[English](README.md) · [设计决策](docs/adr/0001-evidence.md) · [开发进度](docs/PROGRESS.md)

面向编程 Agent 的 Windows 原生工具。

重命名一个配置项后，怎样确认没有遗漏？搜索可能既找到匹配，又漏读文件。Sash 要让 Agent 同时看见这两件事，并在修改后按相同范围复查。

首个里程碑是 Rust 命令行工具，提供工作区文本搜索、覆盖范围、原始字节位置和重复检查。后续计划加入只读 MCP 服务与可取回的命令输出。

**当前阶段** · 项目启动，尚无稳定版。检查能证明什么，见[设计决策](docs/adr/0001-evidence.md)。

## 许可

[MIT](LICENSE)
