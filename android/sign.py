"""Signs the Android app. The key stays on the computer of whoever makes the releases.

    python android/sign.py sign <folder with the key> <unsigned .apk> <signature file to write>
    python android/sign.py attach <signature file> <unsigned .apk> <signed .apk to write>

"sign" makes the key if the folder has none. Keep a copy of it: Android takes an update only from the
same key, so without it everybody has to remove the app first.

The signature file is public. GitHub builds the app again and attaches it, which only works if every
byte is the same. It's Android's "APK Signature Scheme v2", which is all that Android 10 and newer need.
"""
import datetime
import hashlib
import struct
import sys
from pathlib import Path

MAGIC = b"APK Sig Block 42"
V2 = 0x7109871A
RSA_SHA256 = 0x0103


def sized(data):
    return struct.pack("<I", len(data)) + data


def parts(apk):
    """What's in the .apk: its files, the list of them, and the end."""
    end = apk.rfind(b"PK\5\6")
    size, start = struct.unpack_from("<II", apk, end + 12)
    if end < 0 or start + size != end:
        sys.exit("That's not an .apk as it should be.")
    if apk[start - 16:start] == MAGIC:
        sys.exit("It's signed already.")
    return apk[:start], apk[start:end], apk[end:]


def digest(apk):
    chunks = []
    for part in parts(apk):
        for at in range(0, len(part), 1 << 20):
            chunk = part[at:at + (1 << 20)]
            chunks.append(hashlib.sha256(b"\xa5" + struct.pack("<I", len(chunk)) + chunk).digest())
    return hashlib.sha256(b"\x5a" + struct.pack("<I", len(chunks)) + b"".join(chunks)).digest()


def key_in(folder):
    from cryptography import x509
    from cryptography.hazmat.primitives import hashes, serialization
    from cryptography.hazmat.primitives.asymmetric import rsa
    from cryptography.x509.oid import NameOID

    key_file, cert_file = folder / "madara-key.pem", folder / "madara-cert.pem"
    if not key_file.exists():
        folder.mkdir(parents=True, exist_ok=True)
        key = rsa.generate_private_key(public_exponent=65537, key_size=3072)
        name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "Madara")])
        now = datetime.datetime.now(datetime.timezone.utc)
        cert = (x509.CertificateBuilder().subject_name(name).issuer_name(name).public_key(key.public_key())
                .serial_number(x509.random_serial_number()).not_valid_before(now - datetime.timedelta(days=1))
                .not_valid_after(now + datetime.timedelta(days=365 * 50)).sign(key, hashes.SHA256()))
        key_file.write_bytes(key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()))
        cert_file.write_bytes(cert.public_bytes(serialization.Encoding.PEM))
        print(f"Made a new key in {folder}. Keep a copy of it somewhere safe.")
    key = serialization.load_pem_private_key(key_file.read_bytes(), None)
    return key, x509.load_pem_x509_certificate(cert_file.read_bytes())


def sign(folder, apk):
    from cryptography.hazmat.primitives import hashes, serialization
    from cryptography.hazmat.primitives.asymmetric import padding

    key, cert = key_in(folder)
    cert = cert.public_bytes(serialization.Encoding.DER)
    algorithm = struct.pack("<I", RSA_SHA256)
    data = sized(sized(algorithm + sized(digest(apk)))) + sized(sized(cert)) + sized(b"")
    signature = key.sign(data, padding.PKCS1v15(), hashes.SHA256())
    public = key.public_key().public_bytes(serialization.Encoding.DER, serialization.PublicFormat.SubjectPublicKeyInfo)
    signer = sized(data) + sized(sized(algorithm + sized(signature))) + sized(public)
    value = sized(sized(signer))
    pair = struct.pack("<QI", 4 + len(value), V2) + value
    size = struct.pack("<Q", len(pair) + 24)
    print("The certificate's SHA-256:", hashlib.sha256(cert).hexdigest())
    return size + pair + size + MAGIC


def attach(block, apk):
    files, listing, end = parts(apk)
    # The list of files is further back now.
    end = end[:16] + struct.pack("<I", len(files) + len(block)) + end[20:]
    return files + block + listing + end


def main():
    if len(sys.argv) != 5 or sys.argv[1] not in ("sign", "attach"):
        sys.exit(__doc__)
    what, first, apk, out = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]).read_bytes(), Path(sys.argv[4])
    out.write_bytes(sign(first, apk) if what == "sign" else attach(first.read_bytes(), apk))


main()
