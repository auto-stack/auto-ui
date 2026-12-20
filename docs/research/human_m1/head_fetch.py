"""Download the CC BY 4.0 FLAME Open geometry-only redistribution. No other assets."""
from hashlib import sha1, sha256
from pathlib import Path
from urllib.request import Request, urlopen

DIR = Path(__file__).resolve().parents[3] / 'artifacts/age-human-m1/deps/flame'
ENDPOINT = 'https://api.github.com/repos/callabledev/callable-lipsync/git/blobs/'
MIRROR = 'https://research.callable.com.ai/lipsync/assets/'
BLOB = 'f82613dfafee5e789bc373a2958fdb59ce129542'
TABLE = 'e06a45d049720e06455c3fbbbc1edca925431ad3'
DIGEST = "6bf7806912248fb0902dc461da6ca054428ff04461dd3e2c1705177ef85086ef"
SCHEMA = "d6bc50b37a991f511a90840c2229183eb1a3d9086a5aa64e80453cf70a11ed0d"


def git_id(data):
    return sha1(f'blob {len(data)}\0'.encode() + data).hexdigest()


def matches(path, tag):
    return path.is_file() and git_id(path.read_bytes()) == tag


def fetch(name, remote, tag, digest, length):
    path = DIR/name
    if path.exists():
        if not matches(path, tag) or sha256(path.read_bytes()).hexdigest() != digest:
            raise ValueError(f'Existing {path} differs; preserve and review it first')
        return
    for endpoint in (MIRROR+remote, ENDPOINT+tag):
        try:
            headers = {'Accept':'application/vnd.github.raw+json'} if endpoint.startswith(ENDPOINT) else {}
            with urlopen(Request(endpoint, headers=headers), timeout=90) as response:
                data = response.read(length+1)
        except OSError as error:
            print(f"{endpoint}: {error}")
            continue
        if len(data)==length and git_id(data)==tag and sha256(data).hexdigest()==digest:
            with path.open("xb") as f:
                f.write(data)
            return
    raise OSError(f'No matching geometry release for {name}')


def main():
    DIR.mkdir(parents=True,exist_ok=True)
    fetch("flame-table.json", "flame.json", TABLE, SCHEMA, 703)
    fetch("open.bin", "flame.bin", BLOB, DIGEST, 15196652)
    print("Verified FLAME Open browser geometry", DIGEST)


if __name__ == '__main__':
    main()
