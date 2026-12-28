"""Takes a copy of the backup service back, in the folder where it runs. docs/ops/backup.md, "With a copy of the backup service".

restore.py copies         the list
restore.py get <id>       restored/imobflix.dump and restored/files.tar, and restored/missing.txt when the copy misses files
restore.py put [<list>]   the files of files.tar go to the storage of the site: the missing ones, or the ones of the list"""
import os
import shutil
import subprocess
import sys
import tarfile
import urllib.error

import backup


def restic(*arguments, **options):
    env = {"PATH": os.environ["PATH"], "RESTIC_REPOSITORY": os.environ["BACKUP_REPOSITORY"], "RESTIC_PASSWORD": os.environ["BACKUP_PASSWORD"],
           "AWS_ACCESS_KEY_ID": os.environ["BACKUP_KEY_ID"], "AWS_SECRET_ACCESS_KEY": os.environ["BACKUP_KEY_SECRET"]}
    return subprocess.Popen(["restic", "--no-cache", "--no-lock", *arguments], env=env, **options)


def copies():
    if restic("snapshots").wait():
        raise backup.Failed("a lista não abriu")
    print("complete: tem todos os arquivos. incomplete: faltam arquivos. Sem nenhuma das duas: não foi conferida")


def get(id):
    """Each file has another name until the end: half a copy is never taken for a whole one."""
    os.makedirs("restored", mode=0o700, exist_ok=True)
    names = ["restored/imobflix.dump", "restored/files.tar"]
    pieces, copied, missing = 0, 0, None
    with restic("dump", "--host", "imobflix", "--path", "/imobflix.tar", id, "/imobflix.tar", stdout=subprocess.PIPE) as running:
        try:
            with open(f"{names[0]}.part", "wb") as dump, tarfile.open(f"{names[1]}.part", "w", format=tarfile.PAX_FORMAT) as files, \
                    tarfile.open(fileobj=running.stdout, mode="r|") as copy:
                for entry in copy:
                    content = copy.extractfile(entry)
                    if entry.name.startswith("database/"):
                        shutil.copyfileobj(content, dump)
                        pieces += 1
                    elif entry.name == backup.MISSING:
                        missing = content.read()
                    else:
                        backup.add(files, entry.name.removeprefix("files/"), entry.size, content, entry.pax_headers.get(backup.TYPE))
                        copied += 1
            # restic only says at the end whether the copy was whole.
            while running.stdout.read(backup.PIECE):
                pass
        except tarfile.TarError:
            pieces = 0
    if running.returncode or not pieces:
        raise backup.Failed("a cópia não veio inteira, ou não é do serviço: nada foi trocado")
    for name in names:
        os.replace(f"{name}.part", name)
    print(f"cópia inteira: banco e {copied} arquivos, em restored/")
    if missing is None:
        print("ATENÇÃO: esta cópia não foi conferida, e pode faltar arquivo")
    # One of another copy stays: it is the list to look for in this one.
    elif missing:
        with open("restored/missing.txt", "wb") as file:
            file.write(missing)
        print(f"ATENÇÃO: faltam {missing.count(b'\n')} arquivos nesta cópia. A lista está em restored/missing.txt")


def ask(path, query=(), **sent):
    return backup.ask(os.environ["S3_ENDPOINT"], os.environ["S3_ACCESS_KEY"], os.environ["S3_SECRET_KEY"], path, query, **sent)


def put(listed=None):
    """What is in the storage and not in the copy stays. Interrupted, it is only repeated."""
    wanted = None
    if listed:
        with open(listed, encoding="utf-8") as file:
            wanted = set(file.read().split("\n")) - {""}
        if not wanted:
            raise backup.Failed("a lista está vazia: não há o que pôr de volta")
    there, done, had = set(backup.names_of_files(ask)), set(), 0
    with tarfile.open("files.tar") as copy:
        for entry in copy:
            if wanted is None and entry.name in there:
                had += 1
            elif wanted is None or entry.name in wanted:
                content = copy.extractfile(entry).read()
                ask(f"/imobflix-private/{entry.name}", body=content, kind=entry.pax_headers.get(backup.TYPE)).close()
                done.add(entry.name)
    print(f"arquivos de volta: {len(done)}; já estavam lá: {had}")
    for name in sorted((wanted or set()) - done):
        print(f"não está na cópia: {name}")


if __name__ == "__main__":
    os.umask(0o077)
    try:
        {"copies": copies, "get": get, "put": put}[sys.argv[1]](*sys.argv[2:])
    except backup.Failed as failed:
        sys.exit(f"ERRO: {failed}")
    except urllib.error.URLError as error:
        sys.exit(f"ERRO: o armazenamento dos arquivos não aceitou: {error}. Repita o comando: o que já voltou fica")
