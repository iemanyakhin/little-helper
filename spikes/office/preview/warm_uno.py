"""Warm-instance preview: one long-lived soffice, conversions over UNO (no per-file startup).

Run with LibreOffice's bundled Python (has `uno`):
  /Applications/LibreOffice.app/Contents/Resources/python preview/warm_uno.py fixtures/*.xlsx ...
"""
import os, subprocess, sys, time

import uno
from com.sun.star.beans import PropertyValue

SOFFICE = "/Applications/LibreOffice.app/Contents/MacOS/soffice"
PORT = 2862
PROFILE = "file:///tmp/hearth-lo-warm"
FILTERS = {".xlsx": "calc_pdf_Export", ".pptx": "impress_pdf_Export", ".docx": "writer_pdf_Export"}


def prop(n, v):
    p = PropertyValue(); p.Name, p.Value = n, v; return p


def connect(timeout=60):
    local = uno.getComponentContext()
    resolver = local.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver", local)
    t0 = time.time()
    while True:
        try:
            ctx = resolver.resolve(f"uno:socket,host=127.0.0.1,port={PORT};urp;StarOffice.ComponentContext")
            return ctx.ServiceManager.createInstanceWithContext("com.sun.star.frame.Desktop", ctx)
        except Exception:
            if time.time() - t0 > timeout:
                raise
            time.sleep(0.2)


def main(files):
    out = os.path.abspath("out/preview/warm"); os.makedirs(out, exist_ok=True)
    t0 = time.time()
    proc = subprocess.Popen([SOFFICE, f"-env:UserInstallation={PROFILE}", "--headless", "--norestore",
                             "--nologo", f"--accept=socket,host=127.0.0.1,port={PORT};urp;"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    desktop = connect()
    print(f"instance start+connect: {time.time()-t0:.2f}s")
    try:
        for rnd in (1, 2):
            for f in files:
                ext = os.path.splitext(f)[1]
                t = time.time()
                doc = desktop.loadComponentFromURL(uno.systemPathToFileUrl(os.path.abspath(f)), "_blank", 0,
                                                   (prop("Hidden", True), prop("ReadOnly", True)))
                dst = os.path.join(out, os.path.basename(f) + ".pdf")
                doc.storeToURL(uno.systemPathToFileUrl(dst), (prop("FilterName", FILTERS[ext]),))
                doc.close(True)
                print(f"round {rnd} {f}: {time.time()-t:.2f}s")
    finally:
        try:
            desktop.terminate()
        except Exception:
            pass
        proc.wait(timeout=20)


if __name__ == "__main__":
    main(sys.argv[1:])
