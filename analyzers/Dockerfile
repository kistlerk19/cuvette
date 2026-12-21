FROM python:3.14-slim@sha256:f184ac0582d6fbb935f7398493e0e2dc0a378afb0ee0ce9fe9cf42529e419f76
COPY src/vette_analyzers /app/vette_analyzers
USER 65532:65532
# -I keeps Python from importing modules out of the working directory or environment.
ENTRYPOINT ["python", "-I", "/app/vette_analyzers/fileinfo.py"]
