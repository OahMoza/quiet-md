# UPSTREAM · quiet.md 上游跟踪

本仓是 [s1dashu/quiet-md](https://github.com/s1dashu/quiet-md) 的 fork，为 kb-desk 提供 UI 层。
本文件记录 pin 与合并节奏；动手前先读这里。

## 当前状态

| 项 | 值 |
|---|---|
| 父库 | https://github.com/s1dashu/quiet-md |
| fork | https://github.com/OahMoza/quiet-md |
| 产品 pin | `v0.2.1`（本机 `quiet.exe` 0.2.1） |
| pin commit | `a3a866c4aa0c1e43437369b64827ec8c6ae1c52e` |
| `main` | 集成分支 = `upstream-tracking` + 本地提交 |
| `upstream-tracking` | `8b6f4ba69f21bed50234ed1dfd4eec78b05b124f`（镜像 `upstream/main`） |
| 上次合并 | 2026-12-03（fork 创建，未改引擎源码） |
| 下次检查 | 2026-01-03 |
| 本地补丁 | 0 条 |

## 分支约定

| 分支 | 用途 |
|---|---|
| `main` | 我们的集成/发布分支；只接受「合并上游」与「本地补丁」两类提交 |
| `upstream-tracking` | 镜像 `upstream/main`，用于 review 与合并 |
| `patch/<slug>` | 本地补丁分支（MVP 阶段默认不开） |

## 合并节奏

1. 每 1 个月一次，或上游出现我们需要的修复时：`git fetch upstream`。
2. 在 `upstream-tracking` 上 review：`git log --oneline main..upstream/main`。
3. 合并进 `main` 后验证：quiet 自带测试套件 + `ops-kb desk sync` 端到端。
4. 全绿才推 `main`，并更新本文件的 pin 与日期；不追每周 beta。

## 本地补丁登记

| 补丁 | 分支 | 上游状态 | 备注 |
|---|---|---|---|
| — | — | — | 暂无 |

## 工具链现状

本机缺 MSVC `link.exe`，`cargo build` 无法产出；当前用现成 `quiet.exe`。
补丁落地前需先解决 Windows 链接器（MSVC Build Tools），或至少能跑 `cargo check` 做不链接检查。
