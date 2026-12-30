// Loaded by the actual extension host in a disposable, trusted fixture workspace.
const vscode = require('vscode');
const assert = require('node:assert/strict');
const fs = require('node:fs');

exports.run = async function () {
    const root = vscode.workspace.workspaceFolders[0].uri;
    const open = name => vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, name));
    const doc = await open('app.ui');
    assert.equal(doc.languageId, 'canto-ui');
    await vscode.window.showTextDocument(doc);
    const ext = vscode.extensions.getExtension('canto-local.canto-canvas');
    assert.ok(ext);
    await ext.activate();
    const css = await open('style.css');
    async function until(check) {
        for (let i = 0; i < 50; i++) {
            if (await check()) return;
            await new Promise(resolve => setTimeout(resolve, 100));
        }
        throw Error('Timed out awaiting ' + check);
    }
    await until(async () => {
        const defs = await vscode.commands.executeCommand('vscode.executeDefinitionProvider', css.uri, new vscode.Position(0, 2));
        return defs.some(d => (d.targetUri ?? d.uri).fsPath === doc.uri.fsPath);
    });
    await vscode.commands.executeCommand('canto.inspectTree');
    await until(() => vscode.window.activeTextEditor?.document.languageId === "json");
    const result = JSON.parse(vscode.window.activeTextEditor.document.getText());
    assert.equal(result.nodes[1].id, 'save');
    assert.equal(result.nodes[1].bounds[2], 180);
    await vscode.window.showTextDocument(doc);
    await vscode.commands.executeCommand('canto.preview');
    await until(() => vscode.window.tabGroups.all.flatMap(group => group.tabs).some(tab => tab.label === 'Canto Preview'));
    fs.writeFileSync(vscode.Uri.joinPath(root, 'passed').fsPath, vscode.version);
};
