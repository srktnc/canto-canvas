const vscode = require('vscode');
const { LanguageClient, TransportKind } = require('vscode-languageclient/node');

let client;
exports.activate = async function () {
    const command = vscode.workspace.getConfiguration('canto').get('executable', 'canto');
    const server = { command, args: ['lsp'], transport: TransportKind.stdio };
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
