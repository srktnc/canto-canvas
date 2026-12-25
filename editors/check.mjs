import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = name => JSON.parse(readFileSync(new URL('./vscode/' + name, import.meta.url), 'utf8'));
const manifest = read('package.json');
const [language] = manifest.contributes.languages;
const [registration] = manifest.contributes.grammars;
const grammar = read(registration.path);
assert.equal(registration.language, language.id);
assert.equal(registration.scopeName, grammar.scopeName);
assert.deepEqual(grammar.fileTypes.map(ext => '.' + ext), language.extensions);
assert.equal(manifest.capabilities.untrustedWorkspaces.supported, false);
const [style, binding, xml] = grammar.patterns;
assert.match('<Style>', new RegExp(style.begin));
assert.match('</Style>', new RegExp(style.end));
assert.equal(style.patterns[0].include, 'source.css');
assert.match('{gain}', new RegExp(binding.match));
assert.equal(xml.include, 'text.xml');
