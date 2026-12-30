const vscode = require('vscode');
const { LanguageClient } = require('vscode-languageclient/node');

const { execFile } = require('node:child_process');
const { promisify } = require('node:util');
const fs = require('node:fs/promises');
const path = require('node:path');
const run = promisify(execFile);

async function inspect(command, preview) {
    const doc = vscode.window.activeTextEditor?.document;
    if (!vscode.workspace.isTrusted || doc?.uri.scheme !== 'file' || !doc.fileName.endsWith('.ui')) {
        return vscode.window.showWarningMessage('Open a local .ui file in a trusted workspace.');
    }
    if (doc.isDirty) return vscode.window.showWarningMessage('Save your component before previewing.');
    const view = doc.fileName;
    const stem = view.slice(0, -3);
    const cwd = path.dirname(view);
    const exists = file => fs.stat(file).then(s => s.isFile(), () => false);
    const css = await exists(stem + '.css') ? stem + '.css' : path.join(cwd, 'style.css');
    const props = stem + '.props.json';
    const args = [preview ? 'snapshot' : 'tree', view, css];
    let dir;
    try {
        if (preview) {
            dir = await fs.mkdtemp(path.join(require('node:os').tmpdir(), 'canto-preview-'));
            args.push(path.join(dir, 'preview.png'));
        }
        if (await exists(props)) args.push('--props', props);
        const { stdout } = await run(command, args, {cwd, timeout: 30000, maxBuffer: 8 * 1024 * 1024});
        if (preview) {
            const image = await fs.readFile(args[3]);
            const panel = vscode.window.createWebviewPanel('canto.preview', 'Canto Preview', vscode.ViewColumn.Beside, {enableScripts: false, localResourceRoots: []});
            panel.webview.html = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:"><img width="100%" alt="Canto preview" src="data:image/png;base64,${image.toString('base64')}">`;
        } else {
            const output = await vscode.workspace.openTextDocument({language:'json', content:JSON.stringify(JSON.parse(stdout), null, 2)});
            await vscode.window.showTextDocument(output, vscode.ViewColumn.Beside);
        }
    } catch (err) {
        vscode.window.showErrorMessage(err.stderr || err.message);
    } finally {
        if (dir) await fs.rm(dir, {recursive:true, force:true});
    }
}
let client;
exports.activate = async function (context) {
    const command = vscode.workspace.getConfiguration('canto').get('executable', 'canto');
    for (const [name,preview] of [['canto.preview',true],['canto.inspectTree',false]]) {
        context.subscriptions.push(vscode.commands.registerCommand(name, () => inspect(command,preview)));
    }
    // Explicit TransportKind.stdio appends --stdio. The executable default uses plain pipes.
    const server = { command, args: ['lsp'] };
    client = new LanguageClient('canto-canvas', 'Canto Canvas', server, {
        documentSelector: [
            { scheme: 'file', language: 'canto-ui' },
            { scheme: 'file', language: 'css', pattern: '**/style.css' },
            { scheme: 'file', language: 'css', pattern: '**/*.canto.css' },
        ],
    });
    await client.start();
};

exports.deactivate = () => client?.stop();
