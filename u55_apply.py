"""Apply a narrow, mandatory compile-time MCP ceiling to a disposable pinned Codex tree."""
import argparse
import hashlib
import pathlib
import subprocess

COMMIT = '3d86e43b075adeba2193ec5c22ac92f55afd82e6'
CORE = 'codex-rs/core/src/thread_manager.rs'
SUITE = 'codex-rs/exec/tests/suite/mod.rs'
PINS = {CORE: 'b11e9bfae967eb9efb5b6e9439dbc88f70e89578', SUITE: '29ea858da5eba84b501f646841ff2ebb5159278e', 'codex-rs/models-manager/models.json': '56e0f43cb66259e3b8d5a59d8ff12f41e1c8be06'}
ANCHOR = '        let session_source = session_source.unwrap_or_else(|| self.session_source.clone());\n        if thread_extension_init.get::<InheritedSessionId>().is_some()'
INSERT = '''        let session_source = session_source.unwrap_or_else(|| self.session_source.clone());
        // Dedicated host build: restriction only. No runtime override or default allow.
        {
            use codex_extension_api::{ToolName, ToolPolicy};
            let raw = env!("CODEX_HOST_TOOL_CEILING", "dedicated build requires a fixed MCP ceiling");
            let invalid = || CodexErr::InvalidRequest("invalid dedicated MCP ceiling".to_owned());
            let valid = |s: &str| !s.is_empty() && s.len() <= 96
                && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
            let mut seen = std::collections::BTreeSet::new();
            let mut namespace_pin = None;
            let mut allowed = Vec::new();
            for entry in raw.split(',') {
                let (namespace, name) = entry.split_once('/').ok_or_else(invalid)?;
                if !namespace.starts_with("mcp__") || namespace.len() <= 5
                    || !valid(namespace) || !valid(name) || !seen.insert(entry)
                    || namespace_pin.is_some_and(|pin| pin != namespace)
                {
                    return Err(invalid());
                }
                namespace_pin = Some(namespace);
                allowed.push(ToolName::namespaced(namespace, name));
            }
            if allowed.len() != 6 {
                return Err(invalid());
            }
            let mut policy = thread_extension_init.get::<ToolPolicy>()
                .map(|p| (*p).clone()).unwrap_or_default();
            // Never replace a stricter host policy with a broader one.
            allowed.retain(|name| policy.allows(name));
            // Only the root embedded exec path gets the six bounded MCP names.
            // Other roots, guardians and subagents receive an empty ceiling.
            if !matches!(&session_source, SessionSource::Exec) || parent_thread_id.is_some() {
                allowed.clear();
            }
            policy.allowed_tools = Some(allowed);
            policy.expose_additional_permissions = false;
            thread_extension_init.insert(policy);
        }
        if thread_extension_init.get::<InheritedSessionId>().is_some()'''


def blob(data):
    return hashlib.sha1(f'blob {len(data)}\0'.encode() + data).hexdigest()


def patch(text):
    if text.count(ANCHOR) != 1:
        raise ValueError('startup anchor missing or ambiguous')
    return text.replace(ANCHOR, INSERT, 1)


def apply(root, fixture):
    root = pathlib.Path(root).resolve()
    if subprocess.check_output(['git', '-C', str(root), 'rev-parse', 'HEAD'], text=True).strip() != COMMIT:
        raise ValueError('upstream commit mismatch')
    data = {rel: (root / rel).read_bytes() for rel in PINS}
    for rel, expected in PINS.items():
        if blob(data[rel]) != expected:
            raise ValueError('upstream blob mismatch: ' + rel)
    destination = root / 'codex-rs/exec/tests/suite/u55_cli.rs'
    if destination.exists():
        raise ValueError('fixture already present')
    new_core = patch(data[CORE].decode()).encode()
    new_suite = data[SUITE] + b'\nmod u55_cli;\n'
    # All preconditions checked before any write. Work on a disposable checkout only.
    (root / CORE).write_bytes(new_core)
    (root / SUITE).write_bytes(new_suite)
    destination.write_bytes(pathlib.Path(fixture).read_bytes())
    for p in (root / CORE, root / SUITE, destination):
        print(hashlib.sha256(p.read_bytes()).hexdigest(), p.relative_to(root))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('checkout')
    parser.add_argument('fixture')
    args = parser.parse_args()
    apply(args.checkout, args.fixture)
