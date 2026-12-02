"""Opens a protected PDF with a program that is not ours (PyMuPDF) and reports what it shows.
Usage: python open_pdf.py FILE PASSWORD [PICTURE]   -> prints a JSON report"""
import json
import sys

import pymupdf

file, password = sys.argv[1], sys.argv[2]
document = pymupdf.open(file)
report = {"locked": bool(document.needs_pass), "wrong": document.authenticate("ein ganz falsches passwort")}
report["right"] = document.authenticate(password)
report["encryption"] = document.metadata.get("encryption")
report["title"] = document.metadata.get("title")
report["producer"] = document.metadata.get("producer")
report["text"] = "".join(page.get_text() for page in document)
report["pictures"] = sum(len(page.get_images()) for page in document)
if len(sys.argv) > 3:
    document[0].get_pixmap(dpi=70).save(sys.argv[3])
print(json.dumps(report))
