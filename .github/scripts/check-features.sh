#!/usr/bin/env bash
set -euo pipefail
repo_root=$(git rev-parse --show-toplevel)
cd "$repo_root"
consumer_dir=$(mktemp -d)
trap 'rm -rf "$consumer_dir"' EXIT
mkdir "$consumer_dir/src"
cp .github/feature-smoke.rs "$consumer_dir/src/main.rs"
# Populate the cache from the committed lock before resolving isolated consumers.
cargo fetch --locked

check() {
    local name=$1 defaults=$2 dependency_features=$3 probe_features=$4
    local feature_list=''
    if [[ -n "$dependency_features" ]]; then
        feature_list="\"${dependency_features//,/\", \"}\""
    fi
    cat > "$consumer_dir/Cargo.toml" <<EOF
[package]
name = "gpui-table-feature-consumer"
version = "0.0.0"
edition = "2024"
publish = false

[workspace]

[features]
derive = []
jiff = []
rust_decimal = []
spacetimedb = ["dep:spacetimedb-lib"]
mcp = []

[dependencies]
gpui-table = { path = "$repo_root/crates/gpui-table", default-features = $defaults, features = [$feature_list] }
EOF
    # Each temporary workspace is a Cargo root. Use the same dependency
    # versions and source patches as the workspace that provided the lockfile.
    python3 - "$repo_root/Cargo.toml" >> "$consumer_dir/Cargo.toml" <<'PYTHON'
import json
import sys
import tomllib
from pathlib import Path

manifest = Path(sys.argv[1])
workspace = tomllib.loads(manifest.read_text())
workspace_dependencies = workspace["workspace"]["dependencies"]
print(f'gpui-kit = {json.dumps(workspace_dependencies["gpui-kit"])}')
spacetimedb_version = json.dumps(workspace_dependencies["spacetimedb-lib"])
print(f'spacetimedb-lib = {{ version = {spacetimedb_version}, optional = true }}')
for source, dependencies in workspace.get("patch", {}).items():
    print(f"\n[patch.{json.dumps(source)}]")
    for package, specification in dependencies.items():
        specification = dict(specification)
        if "path" in specification:
            specification["path"] = str((manifest.parent / specification["path"]).resolve())
        fields = ", ".join(f"{key} = {json.dumps(value)}" for key, value in specification.items())
        print(f"{json.dumps(package)} = {{ {fields} }}")
PYTHON
    # Seed each independent graph with workspace versions and matching sources.
    # Resolve its root and feature closure from fetched dependencies offline;
    # the subsequent check keeps that consumer's resolved lockfile fixed.
    cp Cargo.lock "$consumer_dir/Cargo.lock"
    cargo metadata --manifest-path "$consumer_dir/Cargo.toml" --offline --format-version 1 > /dev/null
    echo "Checking isolated $name consumer"
    local args=(--manifest-path "$consumer_dir/Cargo.toml" --target-dir "$repo_root/target/feature-consumers" --locked)
    if [[ -n "$probe_features" ]]; then
        args+=(--features "$probe_features")
    fi
    cargo check "${args[@]}"
}

check default true "" "derive,jiff"
check minimal false "" ""
check derive false "derive" "derive"
check jiff false "jiff" "jiff"
check rust_decimal false "rust_decimal" "rust_decimal"
check spacetimedb false "spacetimedb" "spacetimedb"
check mcp false "mcp" "mcp"
