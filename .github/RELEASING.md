# 发布 oime-script

分支推送和拉取请求会运行 [CI](workflows/ci.yml)。检查包括格式、Clippy、稳定版 Rust 测试，以及用 `Cargo.toml` 声明的最低 Rust 版本核对离线文档、测试解包后的库和示例。版本号或文档变动后，运行 `sh tools/doc.sh` 并提交生成的 HTML。

## 发布新版本

1. 确认待发布的提交已包含正确的版本号、锁文件、修改记录和安装示例。工作流不会修改版本号。
2. 在 GitHub Actions 的 [Release](https://github.com/zaoangod/oime-script/actions/workflows/release.yml) 页面选择 **Run workflow** 可以预演。手动运行只做检查和 `cargo publish --dry-run`。
3. 确认当前提交就是要发布的源码。在仓库根目录执行以下命令。最后一行会触发正式发布。

```bash
version=$(cargo metadata --locked --no-deps --format-version 1 | jq -er '.packages[] | select(.name == "oime-script") | .version')
git tag -a "v$version" -m "发布 oime-script $version" && git push origin "refs/tags/v$version"
```

[发布工作流](workflows/release.yml) 只接受新建的版本标签。标签必须与 `Cargo.toml` 的版本完全一致，前缀为 `v`。检查通过后，先发布到 crates.io，再创建带自动生成说明的 GitHub Release。带预发布标识的版本会标为 Pre-release。

## 权限和重试

- GitHub 的 `crates-io` 环境只允许匹配 `v*.*.*` 的标签。crates.io 的 Trusted Publishing 绑定 `zaoangod/oime-script`、`release.yml` 和该环境。发布任务用 GitHub OIDC 获取短期令牌，退出时撤销令牌，无需在仓库保存个人令牌。
- 如果上传成功后创建 Release 失败，在原运行页面选择 **Re-run failed jobs**。重新运行上传步骤时，工作流会核对已发布包中的 Git 提交。相同提交可跳过上传，已撤回或提交不一致的版本会停止发布。已有的 Release 会保留。
