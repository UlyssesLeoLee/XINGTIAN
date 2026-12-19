---
document_id: P1-10-PLATFORM-SANDBOX-ASSESSMENT
title: 平台与沙箱前置评估
status: PLANNING_ONLY_SANDBOX_NOT_AVAILABLE
date: 2026-12-18
---

# P1-10 平台与沙箱前置评估

## 1. 目的与边界

本文是 P1-10 的**评估 + 只读探针**交付物，用于记录平台与沙箱前置条件的现状，为后续 R1 安全门槛提供输入。

本工作包**明确不做**以下事项：

- 不实现任何沙箱、Supervisor、Network Broker 或命名空间创建逻辑；
- 不创建 namespace、不加载 seccomp profile、不设置 cgroup 限额；
- 不开放公网访问，不修改任何系统配置或宿主状态；
- 不构成安全验收、渗透测试结论或 DEC-04 / DEC-10 的冻结证据。

只读探针脚本见 `tests/scripts/probe_platform.py`；它仅采集本地前置信号，不尝试任何上述动作。

## 2. 上游依据对齐

| 上游条目 | 出处 | 本次对齐结论 |
| --- | --- | --- |
| `DEC-04` 平台与沙箱 | Basic Design §13（原则锁定、技术待验）；Detailed Design §13（冻结证据：OS 沙箱/Origin/SSRF 攻击报告） | Linux x86_64 为唯一沙箱生产目标；Windows 仅开发/测试；**未冻结** |
| `DEC-10` 公网开放 | Basic Design §13（R1 默认禁止任意公网 URL，仅 fixture/白名单）；Detailed Design §12.1 部署模式 | `public_web` 暂不放行；公网保持关闭 |
| §6.2 OS 沙箱强制控制 | Detailed Design §6.2 | 非 root、user/mount/net namespace、只读 FS/临时路径、seccomp、capability drop、进程树回收、cgroup memory.max/pids.max/CPU；创建失败返回 `SANDBOX_FAILURE` 且不启动不可信 JS |
| §6.3 / §6.3.1 Network Broker | Detailed Design §6.3、§6.3.1 | 出站双重权限门、DNS rebinding 防护、逐跳重定向校验、效果意图先落盘 |
| DD-016 HTML Parser 与 DOM | Detailed Design §14（`DD-016` / `BD-MOD-10`，R1） | HTML/DOM 由 Rust 核心持有并使用稳定节点 ID；其运行域受本文所述 Site Lock / 沙箱边界约束，本文不改变解析器实现 |
| DD §12 部署与运维 | Detailed Design §12.1–12.4 | `fixtures_only` 为 R0/R1 默认；`restricted_urls` 需 Sandbox + Broker + P0 SEC Gate；`public_web` 暂不放行；运行时 `ALLOW_UNTRUSTED_WEB=false` 默认 fail-closed |
| `ADR-RED-004` | Basic Design §21；ADV-07 / RED-BD-025 | 客户端身份绑定、Site Lock/响应隔离、跨租户资源复用准则；当前**未冻结** |
| FR-031 / FR-055 / NFR-012 | Basic Design §15 | 公开前禁止无沙箱运行不可信脚本；不可信网页需 OS 进程沙箱；安全门槛不允许例外绕过 |

## 3. 平台矩阵

| 平台 | 定位 | 允许用途 | 禁止用途 | 沙箱前置状态 |
| --- | --- | --- | --- | --- |
| **Linux x86_64** | R1/R2 **唯一沙箱生产安全验收目标** | 受控 fixtures、`restricted_urls`（通过 Gate 后）、R1 沙箱验收、A/B 基线 | 未通过安全 Gate 前的 `public_web` | 需具备 namespace / cgroup v2 / seccomp / capability drop / 非 root 能力；技术待验 |
| **Windows x86_64** | 仅开发/功能验证与 CI | 编译、单元测试、fixture 功能验证、只读探针 | **不得打开不可信网页**，不得作为可联网运行不可信页面的安全基线，不得宣称具备生产沙箱 | `sandbox_available: false`（见 §6 实测） |
| 其他平台 | 不在范围内 | 无 | 不提供任何沙箱或公网能力声明 | 未评估 |

补充约束（对齐 Detailed Design §12.1）：部署入口在策略加载、签名 Capability、存储或审计失败时必须拒绝提供浏览器执行服务；不存在通过客户请求覆盖安全标志的通道。

## 4. 威胁模型大纲

以下为大纲级威胁与控制映射，具体红测仍需独立安全专家审查与真实渗透测试（Basic Design §9.4、Detailed Design §14）。

### 4.1 Site Lock / Origin 隔离

- 威胁：跨站敏感响应流入错误 renderer；页面 JS 自报 tenant/origin 越权； prompting injection 借网页内容改变策略（ADV/RED-BD 系列）。
- 控制：Site/Origin、Same-Origin、CORS、CSP 作为 Web 安全语义；响应按来源分区并实施可见性限制，**不仅做请求地址 ACL**。信任字段由 Supervisor/Broker 绑定，不接受 renderer 自报。缺失隔离时拒绝场景而非放松（fail-closed）。
- 与 `ADR-RED-004` 的关系：Site Lock / 响应隔离与客户端身份绑定的联合准则尚未冻结，不能据此宣称安全。

### 4.2 SSRF 拒绝

- 威胁：DNS rebinding、Alt-Svc、代理穿透、重定向跳转至 loopback/private/link-local/云元数据地址；从 response status 推定业务成功。
- 控制：出站 deny-by-default；在 DNS 解析、连接、每次 redirect、WebSocket 升级、代理转发、上传下载阶段重新校验**实际连接地址**；HTTPS 主机名/SNI/证书/出口策略一致；白名单例外必须可审计。
- 效果边界：可能产生外部效果的动作先持久写入意图记录；无法证明未生效时保持 `uncertain`，不自动重发。

### 4.3 凭证代理

- 威胁：原始密钥进入普通事件流、日志、高基数指标标签或页面 JS；凭证被跨 origin/跨租户复用。
- 控制：凭证代理只提供最小必要、短期有效的会话材料；授权 token 绑定 tenant、agent、origin、action_type、目标摘要与过期时间；Cookie/Auth 仅作为风险信号而非幂等保证。代理故障时 fail-closed。

### 4.4 跨租户资源复用禁令（对齐 `ADR-RED-004`）

- 威胁：Context Pool "逻辑清空" 后在 JS/Cookies/缓存/共享内存留下跨租户残留（ADV-07、RED-BD-025）。
- 控制：禁止跨租户共享活动脚本进程、凭证、存储、身份敏感缓存；Context Pool 首先仅允许**同租户、同安全域**的空白会话复用；跨租户只复用经过可信性审查的无状态基础设施（Rust 代码/字节码/字体等只读资源）。沙箱进程只可复用给同租户、同安全边界、同站点锁策略的任务；Context 丢弃后销毁私有存储分区并回收进程。

### 4.5 进程树资源回收

- 威胁：同步 JS 死循环阻塞，协作式取消无法回收资源；OOM 击穿其他保护域；残留子进程与 FD。
- 控制：Supervisor 执行 OS 强制 kill 并回收整个进程树与 cgroup；CPU/内存/PID/FD 多维硬限额；内存以进程树 RSS sum、PSS、cgroup `memory.current` 并行报告且口径不得互相当作恒等；CPU 以进程树 CPU 秒衡量。宿主 kill 成功不能证明外部效果未发生。

## 5. 所需权限 / 能力与 fail-closed 要求

| 能力 | 用途 | 只读探针可观测信号 | 缺失时行为 |
| --- | --- | --- | --- |
| user namespace | 非 root 运行、uid/gid 映射 | `/proc/sys/kernel/unprivileged_userns_clone`（若存在）、`os.unshare`（仅检测，不调用） | 拒绝启动不可信 JS |
| mount namespace | 只读文件系统 / 临时路径隔离 | `/proc/self/ns/mnt` 所在目录可见性 | 拒绝启动 |
| net namespace | 阻止 Worker 直接访问 Host 网络 | `/proc/self/ns/net` 所在目录可见性 | 拒绝启动 |
| cgroup v2 | `memory.max` / `pids.max` / CPU 硬限额 | `/sys/fs/cgroup/cgroup.controllers`（或 unified 路径） | 拒绝 admission；`SANDBOX_FAILURE` |
| seccomp（或等价 syscall 限制） | 限制系统调用面 | `/proc/self/status` 的 `Seccomp:` 字段（仅信号，非策略验证） | 拒绝启动 |
| capability drop | 去除不必要内核权限 | 需后续专门验收；本探针不验证 | 拒绝启动 |
| PID/FD 上限与进程树回收 | 防死循环与泄露 | 需 Supervisor 实现后验收；本探针不验证 | 终止保护域并回收 |
| Network Broker 出口权限 | 双重权限门 / fencing | 需后续验收；本探针不验证 | 拒绝全部 outbound |
| 凭证代理可用性 | 最小必要短期会话材料 | 需后续验收；本探针不验证 | 拒绝相关任务 |

**fail-closed 总则**：沙箱策略创建失败、namespace/cgroup/seccomp 任一不可用、Origin 隔离缺失、Policy Gate 不可用、capability 安全含义未知或凭证代理故障时，必须返回 `SANDBOX_FAILURE` 或拒绝任务，或降级到明确显示且已授权的受控能力；**不得**自动切换到更宽松配置或 Chromium backend 后报告成功。安全相关标志不允许由客户请求覆盖；`ALLOW_UNTRUSTED_WEB=false`、`REQUIRE_SANDBOX=true`、`ENFORCE_NETWORK_BROKER=true` 为默认安全基线。探针只报告 `sandbox_available` 信号，即使返回 `true` 也**不等于**沙箱已就绪或已通过验收。

## 6. 实测结果

在 2026-12-18 的 Windows 主机上实际执行：

```console
$ python3 tests/scripts/probe_platform.py
```

真实输出如下（逐字记录）：

```text
Platform & Sandbox Prerequisite Probe (read-only)
================================================
python_version          : 3.13.14 (CPython)
python_executable       : C:\Users\leo19\.workbuddy\binaries\python\versions\3.13.12\python3.exe
platform.system()       : Windows
platform.machine()      : AMD64
platform.release()      : 11
platform.node()         : UlyssesPC
------------------------------------------------
is_linux                : False
/proc/self/ns exists    : False
os.unshare available    : False
cgroup v2 detected      : False
cgroup v2 paths         : (none)
seccomp mode            : None
unprivileged_userns     : None
------------------------------------------------
sandbox_available: false
reason: host is not Linux (platform.system()='Windows'); DEC-04 designates Linux x86_64 as the only sandbox production target
DEC-04 / DEC-10: PRINCIPLE_LOCKED_TECH_PENDING / PUBLIC_WEB_CLOSED
note: 只读前置探测：未创建 namespace、未修改系统、未联网；DEC-04/DEC-10 未冻结，公网保持关闭，本文不构成安全验收。
No namespace created, no system change, no network access attempted.
```

退出码：`0`（探测本身成功完成；报告的 `sandbox_available: false` 不是探测失败）。

机器可读模式 `python3 tests/scripts/probe_platform.py --json` 同样返回 rc=0，且 `sandbox_available` 为 `false`、`network_access_attempted` / `namespace_creation_attempted` / `modifications_attempted` 均为 `false`。

**结论**：当前主机为 Windows，无法满足 Linux 沙箱前置条件，与平台矩阵一致；不具备运行不可信网页的条件。此结果仅适用于当前探测主机，不能推断其他 Linux 主机的沙箱可用性。

## 7. 结论与声明

1. 当前状态为 `PLANNING_ONLY_SANDBOX_NOT_AVAILABLE`：仅有原则性平台矩阵与威胁模型大纲，无沙箱实现，无安全验收证据。
2. `DEC-04`（平台与沙箱）与 `DEC-10`（公网开放）均**未冻结**；`ADR-RED-004` 亦未冻结。冻结所需证据（OS 沙箱/Origin/SSRF 攻击报告、Linux sandbox 安全 Gate、P0 SEC Gate）尚未产出。
3. **公网保持关闭**：默认 `fixtures_only`，禁止任意公网 URL；`restricted_urls` 与 `public_web` 均不得在本次评估基础上放行。
4. 本文及只读探针**不构成安全验收**，不可替代独立安全专家审查与真实渗透测试；不得据此宣称"引擎已具备生产沙箱"或"安全门槛已通过"。
5. 后续工作需在 Linux x86_64 上完成沙箱 POC、SEC 红测与 ADR 冻结后另行评估；本工作包不修改任何源码、配置或测试注册信息。
