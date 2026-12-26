FROM postgres:18.7@sha256:5bf055c7e002b432aea71501b03b09c53097f68e4456a87529efb48637fae579 AS postgres
RUN mkdir -p /opt/pg/lib \
    && cp /usr/lib/postgresql/18/bin/pg_dump /opt/pg/ \
    && ldd /opt/pg/pg_dump | awk '$2 == "=>" && $3 !~ /\/lib[cm]\.so/ {print $3}' | xargs cp -L -t /opt/pg/lib

FROM restic/restic:0.20.0@sha256:93999df80d4ac6cb148e82d2ef1fe6a81996f17ff535e772723538211b31555a AS restic

FROM python:3.14.11-slim-trixie@sha256:6d1ef73b35eb9aa9e2e268517bc82e2e8ec7a74dbac397b46c70b020331084d0
COPY --from=postgres /opt/pg /opt/pg
COPY --from=restic /usr/bin/restic /usr/local/bin/restic
COPY backup.py restore.py /opt/
USER 65534
RUN LD_LIBRARY_PATH=/opt/pg/lib /opt/pg/pg_dump --version && restic version
CMD ["python3", "-u", "/opt/backup.py"]
