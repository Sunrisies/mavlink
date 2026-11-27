#!/usr/bin/env bash
# 打包发布产物：release 二进制 + systemd 单元 + .env 模板 + 文档。
#
# 用法：
#   ./deploy/package.sh              # 常规打包（不改版本号，可复现）
#   AUTO_BUMP_VERSION=1 ./deploy/package.sh   # 打包前自动递增 patch 版本
#
# 产物：dist/sunrise-mavlink-<version>-<target>.tar.gz
set -euo pipefail

cd "$(dirname "$0")/.."
PROJECT=sunrise-mavlink-server
FEATURES="${FEATURES:-trace-upload,sensor-water-quality}"

# 1. 读取版本号（打包前读，bump 由 build.rs 按 env 决定）
VERSION_BEFORE=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)"/\1/')

# 2. 构建 release（AUTO_BUMP_VERSION=1 时 build.rs 会递增 patch）
cargo build --release --features "$FEATURES"

VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)"/\1/')
TARGET=$(rustc -vV | sed -n 's/^host: //p')
NAME="sunrise-mavlink-${VERSION}-${TARGET}"
STAGING="dist/${NAME}"

echo "打包: ${NAME}（构建前版本 ${VERSION_BEFORE}）"

# 3. 组装产物目录
rm -rf "$STAGING"
mkdir -p "$STAGING/bin" "$STAGING/deploy"

cp target/release/"$PROJECT" "$STAGING/bin/"

# systemd 单元指向 release 二进制
sed 's#target/debug/#target/release/#' deploy/sunrise-mavlink.service \
  > "$STAGING/deploy/sunrise-mavlink.service"

# .env 模板：去掉 TRACE_TOKEN 等密钥值，保留结构与注释说明
if [ -f .env ]; then
  sed -E 's/^(TRACE_TOKEN|MQTT_PASSWORD)=.*/\1=  # 部署时填写/' .env > "$STAGING/.env.example"
fi

# 文档
cp README.md "$STAGING/" 2>/dev/null || true
cp -r docs "$STAGING/docs" 2>/dev/null || true

# 4. 生成校验和与安装说明
( cd "$STAGING" && sha256sum bin/"$PROJECT" > SHA256SUMS )
cat > "$STAGING/INSTALL.md" <<EOF
# 安装

1. 解压到目标位置（建议 /opt/sunrise-mavlink）
2. 配置：cp .env.example .env && vi .env  （填写 MQTT 凭据、TRACE_TOKEN 等）
3. 安装 systemd 单元：
   sudo cp deploy/sunrise-mavlink.service /etc/systemd/system/
   # 如解压路径不同，修改 ExecStart/WorkingDirectory 指向实际目录
   sudo systemctl daemon-reload
   sudo systemctl enable --now sunrise-mavlink
4. 查看运行：journalctl -u sunrise-mavlink -f

版本: ${VERSION}
目标: ${TARGET}
功能特性: ${FEATURES}
EOF

# 5. 打 tar
tar -C dist -czf "dist/${NAME}.tar.gz" "$NAME"
rm -rf "$STAGING"

echo "完成: dist/${NAME}.tar.gz"
ls -la "dist/${NAME}.tar.gz" | awk '{printf "产物大小: %.1f MB\n", $5/1048576}'
