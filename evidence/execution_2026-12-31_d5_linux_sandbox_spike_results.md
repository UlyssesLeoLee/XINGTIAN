# D-5 GitHub 托管 `ubuntu-24.04` Linux OS 沙箱环境尖刺实测报告

日期：2026-12-31  
定位：**环境尖刺探针实测（spike probe only, NOT sandbox acceptance）**；不是 OS 沙箱安全验收，不使 `release_gate` 或母 WBS `AC-*` 放行。

## 1. 触发方式与运行身份

- 因 GitHub `workflow_dispatch` 强制要求 workflow 文件位于默认分支 `main`（在 `dev` ref 上实测 `POST .../dispatches` 返回 404 `Not Found`），本轮在**不改动 `main`**的前提下给 `.github/workflows/sandbox-spike.yml` 增加了严格限定分支前缀的 `push` 触发（`'sandbox-spike/**'`）：
  - 保留 `workflow_dispatch`（未来该文件进入 `main` 后即可直接在 Actions 页面/API 手动触发任意 ref）；
  - 无 `pull_request` 触发，`dev`/`main` 普通 push 也不会触发，不可信 PR 代码绝不会进入该 workflow。
- 触发推送：从 `dev`（合并提交 `1c24e26`）推送远端分支 `sandbox-spike/run-20261231`。
- GitHub Actions 运行记录：
  - run id：**`53055095107`**
  - 结果：`conclusion = success`，`head_branch = sandbox-spike/run-20261231`
  - 时间：`2026-12-31T23:24:47Z` → `2026-12-31T23:24:57Z`（托管运行总耗时约 **10s**）
  - URL：`https://github.com/UlyssesLeoLee/XINGTIAN/actions/runs/53055095107`
- 原始 artifact（`sandbox-spike-53055095107.zip`）中的 `sandbox_spike.json`、`sandbox_spike.log` 与 `run_metadata.json` 已原样归档在 `evidence/sandbox_spike/`。主会话下载后未手改 JSON 任何字段。

## 2. 托管环境实测结果（逐项如实摘录）

运行平台：`Linux`，内核 `7.0.0-1020-azure`，架构 `x86_64`，发行版 **`Ubuntu 24.04.5 LTS`**，工具链 `rustc 1.100.1` / `cargo 1.100.1`。

| 探针项 | 实测结果 | 关键证据字段 |
|---|---|---|
| user namespace + net namespace | **不可用（受限）** | `unshare -Urn true` 返回 `rc=1`，`user_namespace_available = false` |
| cgroup v2 文件系统/控制器 | **可用（存在）** | `cgroup_v2_available = true`；控制器含 `cpuset, cpu, io, memory, hugetlb, pids, rdma, misc, dmem` |
| cgroup v2 委派可写性 | **不可写（受限）** | 在自身及祖先 cgroup 目录做 `mkdir`+`rmdir` 探测失败，`delegated_writable_mkdir_test = false`、`cgroup_delegated_writable = false` |
| seccomp（`NO_NEW_PRIVS` + BPF filter） | **可用** | `/usr/bin/cc` 编译成功（`compile_rc=0`），子进程探针运行 `probe_run_rc=0`，`prctl_no_new_privs_and_filter_allow_all_child_only = true` |
| 综合可行性结论 | **`partial_primitives_seccomp_only_userns_or_delegation_restricted`** | `sandbox_spike_feasibility` 原值 |

## 3. 对后续路线的工程含义（结论而非承诺）

1. GitHub 托管无特权 `ubuntu-24.04` runner 上，**seccomp 系统调用过滤可直接验证**，但**非特权 user namespace 与 cgroup v2 资源委派均被托管环境安全策略限制**。因此在托管 `ubuntu-24.04` 上只能运行 seccomp-only 或模拟进程隔离 POC，**不能据托管探针宣称实现了完整 namespace+cgroup OS 沙箱**。
2. 与计划 D-5 预案一致：若要推进 `GOV-POC-B`（namespace/mount/seccomp/cgroup v2 沙箱启动器、进程树回收、netns/veth 网络出口隔离拓扑测试）的真实 Linux 验证，需满足下列其一：
   - 准备专用 **Ubuntu 24.04 x86_64 自托管 VM**（建议 ≥4 vCPU / 8GB RAM / 40GB SSD，内核开启 cgroup v2、允许非特权 userns、对 runner 用户委派 cgroup 子树）；安全红线：**self-hosted runner 绝不可跑不可信 PR 代码**，只允许受保护分支或手动触发；或
   - 在托管 runner 上使用明确授权的特权容器/特殊运行环境（需单独安全评审，不属于本轮默认范围）。
3. `release_gate.py` 仍无 `verified_execution.json` 保持 `rc=4`，56 项计划群组测试保持 `未执行`；本轮尖刺不改变任何 SEC 目录与出关状态。
