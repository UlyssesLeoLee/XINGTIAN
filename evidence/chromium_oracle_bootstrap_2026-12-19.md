# P1-12 Chromium Oracle 引导尝试 — 真实输出归档

- 日期：2026-12-19
- 工作包：P1-12「Chromium Oracle 引导尝试」（environment_dependent）
- 分支：`wp-p1-12-oracle`（worktree `F:\XINGTIAN_wt\p1_12`）
- 最终结论：**installed_and_ran**（依赖安装成功、Chromium 下载成功、oracle 测试 2/2 通过）

## 环境

| 项 | 值 |
| --- | --- |
| OS | Microsoft Windows [版本 10.0.26300.9974]（`cmd /c ver` 实测） |
| Node | v22.23.4（`node -v` 实测） |
| npm | 10.9.9（`npm -v` 实测） |
| @playwright/test | 1.56.1（package.json devDependencies） |
| Chromium | 141.0.7390.37（playwright build v1194） |

## 测试内容（先读 specs，未做任何修改）

`tests/playwright/specs/chromium-oracle.spec.ts` 共 2 个测试，加载本地 fixture
`tests/fixtures/forms.html`（file:// URL）：

1. `oracle: locator re-resolution + fill + submit`：getByLabel 填表单、getByRole 点击提交，断言 `#result` 文本。
2. `oracle: form value changes without HTML attribute mutation`：fill 后 `inputValue()` 变化而 `value` HTML attribute 不变（property/attribute 区分）。

spec 文件首行自带声明：`// Oracle ONLY. This suite does not run aiweb-native and cannot prove native browser compatibility.`

## 步骤 1：npm install

命令（于 `tests/playwright/` 内）：

```
npm install --no-audit --no-fund
```

退出码：**0**。真实输出（全文）：

```
added 4 packages in 9s
```

生成 `tests/playwright/package-lock.json`（随本证据一并提交，供供应链审计）。

## 步骤 2：npx playwright install chromium

命令：

```
npx playwright install chromium
```

退出码：**0**。一次成功，无需重试，未改任何系统配置。真实输出关键片段（进度条截取首尾）：

```
Downloading Chromium 141.0.7390.37 (playwright build v1194) from https://cdn.playwright.dev/dbazure/download/playwright/builds/chromium/1194/chromium-win64.zip
|                                                                                |   0% of 148.9 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 148.9 MiB
Chromium 141.0.7390.37 (playwright build v1194) downloaded to C:\Users\leo19\AppData\Local\ms-playwright\chromium-1194
Downloading FFMPEG playwright build v1011 from https://cdn.playwright.dev/dbazure/download/playwright/builds/ffmpeg/1011/ffmpeg-win64.zip
|                                                                                |   1% of 1.3 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 1.3 MiB
FFMPEG playwright build v1011 downloaded to C:\Users\leo19\AppData\Local\ms-playwright\ffmpeg-1011
Downloading Chromium Headless Shell 141.0.7390.37 (playwright build v1194) from https://cdn.playwright.dev/dbazure/download/playwright/builds/chromium/1194/chromium-headless-shell-win64.zip
|                                                                                |   0% of 91 MiB
|■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■■| 100% of 91 MiB
Chromium Headless Shell 141.0.7390.37 (playwright build v1194) downloaded to C:\Users\leo19\AppData\Local\ms-playwright\chromium_headless_shell-1194
```

## 步骤 3：npx playwright test --reporter=list

命令：

```
npx playwright test --reporter=list
```

退出码：**0**。真实输出（全文）：

```
Running 2 tests using 1 worker

  ok 1 specs\chromium-oracle.spec.ts:7:5 › oracle: locator re-resolution + fill + submit (658ms)
  ok 2 specs\chromium-oracle.spec.ts:14:5 › oracle: form value changes without HTML attribute mutation (240ms)

  2 passed (4.5s)
```

结果：**2 passed / 0 failed**。未修改 specs、config 或任何源码。

## 清理与提交范围

- `node_modules/` 被 .gitignore 忽略，未提交。
- 本次运行产生的 `tests/playwright/test-results/`（仅 `.last-run.json`）：.gitignore 的 `/test-results/` 只匹配仓库根目录，未覆盖该子目录，故已直接删除该运行工件（未改 .gitignore）。
- `git status --short` 确认仅剩 `?? tests/playwright/package-lock.json`，无 node_modules / playwright-report / test-results。
- 提交内容仅：本证据文档 + `tests/playwright/package-lock.json`。

## 结论与边界声明（重要）

1. 最终状态：**installed_and_ran**。Playwright 依赖与 Chromium 141.0.7390.37 在本机安装成功，2 项 oracle 参考测试全部通过。
2. **oracle 是 Chromium 参考行为对照，不是本项目引擎**：这些测试运行在真实 Chromium 上，不运行 aiweb-native，通过与否**均不证明 AIWEB 引擎的浏览器兼容性**。
3. **56 项群组计划测试仍未执行**，不得因本次 oracle 通过而将任何群组计划测试标记为 passed。
4. **release gate 保持 BLOCKED**，本次引导尝试不构成放行依据。