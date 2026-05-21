# OpenWith Harness 发布与分发

本文档定义 OpenWith Harness 项目的 CI/CD 流程、平台矩阵、安装方式和版本策略。

---

## CI/CD 流程

### GitHub Actions 工作流

```yaml
# .github/workflows/release.yml
name: Release

on:
  push:
    tags:
      - 'v*'

env:
  CARGO_REGISTRY_TOKEN: ${{ secrets.CARGO_REGISTRY_TOKEN }}

jobs:
  test:
    name: Test Suite
    strategy:
      matrix:
        os: [ubuntu-latest, macos-latest, windows-latest]
        rust: [stable, beta]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-action@${{ matrix.rust }}
        with:
          components: rustfmt, clippy, llvm-tools-preview
      - uses: Swatinem/rust-cache@v2
      - name: Run tests
        run: cargo test --all-features --all-targets
      - name: Run clippy
        run: cargo clippy -- -D warnings
      - name: Check formatting
        run: cargo fmt --check

  build:
    name: Build ${{ matrix.target }}
    needs: test
    strategy:
      matrix:
        include:
          - target: x86_64-unknown-linux-gnu
            os: ubuntu-latest
          - target: aarch64-unknown-linux-gnu
            os: ubuntu-latest
          - target: x86_64-apple-darwin
            os: macos-latest
          - target: aarch64-apple-darwin
            os: macos-latest
          - target: x86_64-pc-windows-msvc
            os: windows-latest
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-action@stable
        with:
          targets: ${{ matrix.target }}
          components: rustfmt, clippy
      - uses: Swatinem/rust-cache@v2
      - name: Build release
        run: |
          cargo build --release --target ${{ matrix.target }}
          # 验证二进制
          ./target/${{ matrix.target }}/release/harness --version
      - name: Upload artifact
        uses: actions/upload-artifact@v4
        with:
          name: harness-${{ matrix.target }}
          path: target/${{ matrix.target }}/release/harness.exe
          if: matrix.os == 'windows-latest'
        env:
          target: ${{ matrix.target }}

  release:
    name: Create Release
    needs: build
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Download artifacts
        uses: actions/download-artifact@v4
      - name: Create Checksums
        run: |
          for f in harness-*/harness*; do
            sha256sum "$f" > "$f.sha256"
          done
      - name: Create Release
        uses: softprops/action-gh-release@v1
        with:
          files: |
            harness-*/harness*
            harness-*/harness*.sha256
          generate_release_notes: true
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```

---

## 平台矩阵

| 平台 | 架构 | 状态 | 二进制命名 |
|-----|------|------|-----------|
| Linux | x86_64 | ✅ GA | `harness-x86_64-unknown-linux-gnu` |
| Linux | aarch64 | ✅ GA | `harness-aarch64-unknown-linux-gnu` |
| Linux | armv7 | 🧪 Testing | `harness-armv7-unknown-linux-gnueabihf` |
| macOS | x86_64 | ✅ GA | `harness-x86_64-apple-darwin` |
| macOS | Apple Silicon | ✅ GA | `harness-aarch64-apple-darwin` |
| Windows | x86_64 | ✅ GA | `harness-x86_64-pc-windows-msvc.exe` |
| Windows | arm64 | 🧪 Testing | `harness-aarch64-pc-windows-msvc.exe` |

---

## 安装方式

### 1. 直接下载二进制

```bash
# Linux/macOS
curl -L https://github.com/harness/harness/releases/latest/download/harness-x86_64-unknown-linux-gnu \
  -o harness
chmod +x harness
sudo mv harness /usr/local/bin/

# Windows (PowerShell)
Invoke-WebRequest `
  -Uri "https://github.com/harness/harness/releases/latest/download/harness-x86_64-pc-windows-msvc.exe" `
  -OutFile "harness.exe"
```

### 2. Homebrew (macOS/Linux)

```bash
brew install harness
```

```ruby
# Formula: Formula/harness.rb
class Harness < Formula
  desc "AI-native development environment"
  homepage "https://github.com/harness/harness"
  url "https://github.com/harness/harness/releases/download/v#{version}/harness-x86_64-apple-darwin.tar.gz"
  sha256 "..."

  def install
    bin.install "harness"
  end
end
```

### 3. Scoop (Windows)

```bash
scoop bucket add harness https://github.com/harness/scoop-bucket
scoop install harness
```

```json
// bucket/harness.json
{
  "version": "0.1.0",
  "url": "https://github.com/harness/harness/releases/download/v0.1.0/harness-x86_64-pc-windows-msvc.exe",
  "hash": "...",
  "bin": "harness.exe",
  "shortcuts": [["Harness", "harness.exe"]]
}
```

### 4. APT (Debian/Ubuntu)

```bash
curl -fsSL https://apt.harness.io/gpg | sudo gpg --dearmor -o /usr/share/keyrings/harness-archive-keyring.gpg
echo "deb [signed-by=/usr/share/keyrings/harness-archive-keyring.gpg] https://apt.harness.io stable main" \
  | sudo tee /etc/apt/sources.list.d/harness.list
sudo apt update && sudo apt install harness
```

```yaml
# debian/harness.list
deb [signed-by=/usr/share/keyrings/harness-archive-keyring.gpg] https://apt.harness.io stable main
```

### 5. Cargo Install

```bash
cargo install harness-cli
```

### 6. Docker

```bash
docker pull harness/harness:latest
docker run -it --rm -v $(pwd):/workspace harness/harness serve
```

```dockerfile
# Dockerfile
FROM rust:1.75-slim as builder
WORKDIR /app
COPY . .
RUN cargo build --release

FROM debian:bookworm-slim
COPY --from=builder /app/target/release/harness /usr/local/bin/
ENTRYPOINT ["harness"]
```

---

## 版本策略

### 语义化版本 (SemVer)

```
主版本号.次版本号.修订号
MAJOR.MINOR.PATCH

- MAJOR: 不兼容的 API 变更
- MINOR: 向后兼容的功能新增
- PATCH: 向后兼容的 bug 修复
```

### 预发布版本

```
v1.0.0-alpha.1      # 内部测试
v1.0.0-beta.1       # 公开测试
v1.0.0-rc.1         # 候选发布
v1.0.0             # 正式发布
```

### 版本标签

| 标签 | 说明 | 自动更新 |
|-----|------|---------|
| `latest` | 最新稳定版 | ✅ |
| `stable` | 最新稳定版 | ✅ |
| `nightly` | 最新开发版 | ❌ |
| `v1-lts` | 1.x 长期支持 | ❌ |

---

## Changelog 格式

使用 Keep a Changelog 规范：

```markdown
# Changelog

All notable changes to this project will be documented in this file.

## [1.0.0] - 2026-05-21

### Added
- Initial stable release
- TUI interface with chat functionality
- Agent Loop with Plan/Agent/YOLO modes
- Built-in tools: read_file, write_file, run_shell, diff
- Context Engine with token budget management

### Changed
- Improved streaming response rendering

### Fixed
- Memory leak in file watcher
- Race condition in tool executor

### Deprecated
- `harness daemon` command (use `harness serve` instead)

### Removed
- Legacy JSON-RPC API (use MCP instead)

### Security
- Fixed prompt injection vulnerability
```

### 自动生成

```bash
# 使用 git-cliff
cargo install git-cliff
git cliff --output CHANGELOG.md
```

```toml
# cliff.toml
[changelog]
header = """
# Changelog\n
All notable changes to this project will be documented in this file.\n
"""
body = """
## [{{ timestamp }}] - {{ version }}\n
{% for group, commits in commits | group_by(attribute="group") %}
### {{ group | upper_first }}\n
{% for commit in commits %}
- {{ commit.message | upper_first }}\n
{% endfor %}
{% endfor %}
"""
```

---

## 发布检查清单

### 发布前

- [ ] 所有测试通过 (`cargo test`)
- [ ] 代码格式化 (`cargo fmt`)
- [ ] Clippy 无警告 (`cargo clippy`)
- [ ] 文档更新 (如果需要)
- [ ] CHANGELOG 更新
- [ ] 版本号更新 (`Cargo.toml`)
- [ ] Git tag 创建

### 发布后

- [ ] GitHub Release 创建
- [ ] 二进制上传完成
- [ ] Homebrew formula 更新
- [ ] Scoop bucket 更新
- [ ] APT repo 更新
- [ ] Docker 镜像推送
- [ ] 文档网站更新
- [ ] 公告发布

---

## 签名验证

### GPG 签名

```bash
# 创建签名密钥
gpg --full-generate-key

# 签署发布
gpg --armor --sign --detach-sign harness-x86_64-unknown-linux-gnu

# 验证签名
gpg --verify harness-x86_64-unknown-linux-gnu.asc harness-x86_64-unknown-linux-gnu
```

### SLSA 供应链安全

```yaml
# .github/workflows/slsa.yml
name: SLSA
on: [push]

jobs:
  build:
    runs-on: ubuntu-latest
    outputs:
      hashes: ${{ steps.hash.outputs.hashes }}
    steps:
      - uses: actions/checkout@v4
      - uses: actions/upload-artifact@v4
        with:
          name: harness
          path: harness
      - id: hash
        run: |
          hash=$(sha256sum harness | cut -d' ' -f1)
          echo "hashes=$hash" >> $GITHUB_OUTPUT

  provenance:
    needs: [build]
    permissions:
      actions: read
      id-token: write
      contents: write
    uses: slsa-framework/slsa-github-generator/.github/workflows/generator_generic_slsa3.yml@v1.9.0
    with:
      base64_subjects: "${{ needs.build.outputs.hashes }}"
```

---

## 持续改进

### 自动化测试覆盖率

```yaml
# 每晚运行完整测试套件
cron: '0 2 * * *'
```

### 性能基准追踪

```bash
# 基准测试
cargo bench

# 与上次比较
cargo benchcmp before.json after.json
```
