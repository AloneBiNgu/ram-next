"""Builds AccountData.password.bin the way upstream RAM's Cryptography.Encrypt does, with real libsodium (PyNaCl).

Run: python -m venv venv && venv/Scripts/pip install pynacl && venv/Scripts/python make_ram_fixture.py
Upstream: RAMHeader || salt(16) || nonce(24) || crypto_secretbox_easy(json, nonce, key) where
key = crypto_pwhash(32, SHA-512(utf8 password), salt, ops=6, mem=128 MiB, ALG_ARGON2I13) (libsodium-net 0.10.0 StrengthArgon.Moderate).
"""

import hashlib
import os
from pathlib import Path

import nacl.bindings as b

HERE = Path(__file__).parent
PASSWORD = "hunter22"
HEADER = b"Roblox Account Manager created by ic3w0lf22 @ github.com ......."
assert len(HEADER) == 64

plain = (HERE / "AccountData.plain.json").read_bytes()
salt = os.urandom(16)
nonce = os.urandom(24)
pw_hash = hashlib.sha512(PASSWORD.encode("utf-8")).digest()
key = b.crypto_pwhash_alg(32, pw_hash, salt, 6, 134217728, b.crypto_pwhash_ALG_ARGON2I13)
box = b.crypto_secretbox(plain, nonce, key)  # MAC(16) || ciphertext, same as crypto_secretbox_easy
(HERE / "AccountData.password.bin").write_bytes(HEADER + salt + nonce + box)
print("wrote AccountData.password.bin with password", PASSWORD)
