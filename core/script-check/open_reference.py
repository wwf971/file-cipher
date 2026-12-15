# An encrypted file opened by another implementation (doc/fcph_impl.md#another-implementation):
# Python's cryptography and argon2-cffi, from the document alone. It says that the layout is what the
# document says, and that a file can be read without this program.
#
#   python3 core/script-check/open_reference.py <encrypted file> <key> [--out DIR]
#
# Opens files of two algorithms (AES-256-GCM, ChaCha20-Poly1305) and of every way of stretching;
# prints what the file holds, and with --out puts it back there (nothing there is written over).
#
#   pip install cryptography argon2-cffi
import hashlib, os, struct, sys, unicodedata

from argon2.low_level import Type, hash_secret_raw
from cryptography.exceptions import InvalidTag
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.ciphers.aead import AESGCM, ChaCha20Poly1305
from cryptography.hazmat.primitives.kdf.hkdf import HKDFExpand

SALT, HEAD, TAG, UNIT = 32, 64, 16, 65536

STRETCH_LIST = [
    ("argon2id-64m", lambda key, salt: hash_secret_raw(key, salt, time_cost=3, memory_cost=64 * 1024, parallelism=1, hash_len=64, type=Type.ID)),
    ("argon2id-256m", lambda key, salt: hash_secret_raw(key, salt, time_cost=4, memory_cost=256 * 1024, parallelism=1, hash_len=64, type=Type.ID)),
    ("scrypt-128m", lambda key, salt: hashlib.scrypt(key, salt=salt, n=2 ** 17, r=8, p=1, maxmem=2 ** 28, dklen=64)),
    ("pbkdf2-sha512-600k", lambda key, salt: hashlib.pbkdf2_hmac("sha512", key, salt, 600_000, 64)),
]
ALGORITHM_LIST = [("aes-256-gcm", AESGCM), ("chacha20-poly1305", ChaCha20Poly1305)]


def nonce(index, flag):
    return b"\0\0\0" + struct.pack(">Q", index) + bytes([flag])


def file_open(path, key_text):
    """-> (what is inside, the algorithm, the way of stretching)"""
    data = open(path, "rb").read()
    salt, head_sealed, rest = data[:SALT], data[SALT:SALT + HEAD + TAG], data[SALT + HEAD + TAG:]
    key = unicodedata.normalize("NFC", key_text).encode()
    for stretch_id, stretch in STRETCH_LIST:
        master = stretch(key, salt)
        for algorithm_id, algorithm in ALGORITHM_LIST:
            cipher = algorithm(HKDFExpand(hashes.SHA512(), 32, f"file-cipher 1 {algorithm_id}".encode()).derive(master))
            try:
                head = cipher.decrypt(nonce(0, 2), head_sealed, None)
            except InvalidTag:
                continue
            assert head[:4] == b"fcph" and head[4] == 1, "another layout"
            payload_len, padded_len = struct.unpack("<QQ", head[8:24])
            assert len(data) == SALT + HEAD + TAG + padded_len + TAG * -(-padded_len // UNIT), "cut short, or something was added"
            out, done, index = b"", 0, 0
            while done < padded_len:
                plain = min(UNIT, padded_len - done)
                unit, rest = rest[:plain + TAG], rest[plain + TAG:]
                out += cipher.decrypt(nonce(index, 1 if done + plain >= padded_len else 0), unit, None)
                done, index = done + plain, index + 1
            return out[:payload_len], algorithm_id, stretch_id
    sys.exit("the key does not open this file (or it is of an algorithm this script does not have)")


def entry_list(inside):
    """-> [(is_folder, path, time in ms, bytes)]"""
    out, at = [], 0
    while inside[at] != 0:
        kind, path_len = inside[at], struct.unpack_from("<H", inside, at + 1)[0]
        path = inside[at + 3:at + 3 + path_len].decode()
        time_ms, size = struct.unpack_from("<qQ", inside, at + 3 + path_len)
        at += 3 + path_len + 16
        out.append((kind == 2, path, time_ms, inside[at:at + size] if kind == 1 else b""))
        at += size if kind == 1 else 0
    assert at == len(inside) - 1, "something follows the end"
    return out


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__ or "open_reference.py <encrypted file> <key> [--out DIR]")
    inside, algorithm_id, stretch_id = file_open(sys.argv[1], sys.argv[2])
    out_dir = sys.argv[sys.argv.index("--out") + 1] if "--out" in sys.argv else None
    print(f"{algorithm_id}, {stretch_id}")
    for is_folder, path, time_ms, content in entry_list(inside):
        print(f"  {'folder' if is_folder else 'file  '} {path}{'/' if is_folder else ''}  {'' if is_folder else len(content)}")
        if out_dir:
            assert all(part not in ("", ".", "..") for part in path.split("/")), "a path that may not be written"
            place = os.path.join(out_dir, *path.split("/"))
            if is_folder:
                os.makedirs(place, exist_ok=True)
            else:
                os.makedirs(os.path.dirname(place), exist_ok=True)
                with open(place, "xb") as file:
                    file.write(content)
