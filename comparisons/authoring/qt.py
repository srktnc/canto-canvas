from pathlib import Path
import json
from PySide6.QtGui import QGuiApplication
from PySide6.QtCore import QUrl
from PySide6.QtQuick import QQuickItem
from PySide6.QtQml import QQmlEngine, QQmlComponent

app = QGuiApplication([])
engine = QQmlEngine()
def items(node):
    yield node
    for child in node.childItems():
        yield from items(child)

for name in ("mixer", "queue", "settings"):
    source = Path(__file__).with_name(name + ".qml").resolve()
    props = json.loads(Path("recipes", name, "view.props.json").read_text())
    component = QQmlComponent(engine, QUrl.fromLocalFile(str(source)))
    root = component.createWithInitialProperties(dict(props,width=420,height=540))
    assert root is not None, component.errorString()
    app.processEvents()
    controls = {item.objectName():item for item in items(root) if item.objectName()}
    if name == "mixer":
        assert not controls["status"].isVisible()
        controls["gain"].setProperty("value",0.75)
        controls["gain"].moved.emit()
        assert controls["reading"].property("text") == "Gain 0.75"
        controls["mute"].clicked.emit()
        assert controls["status"].isVisible()
        controls["mute"].clicked.emit()
        assert not controls["status"].isVisible()
    elif name == "queue":
        opened = []
        root.opened.connect(opened.append)
        controls["Artwork.png"].clicked.emit()
        assert opened == ["Artwork.png"]
    else:
        controls["alerts"].clicked.emit()
        assert root.property("alerts")
        controls["sync"].clicked.emit()
        assert not controls["info"].isVisible()
    print("Qt", name, "passed")
