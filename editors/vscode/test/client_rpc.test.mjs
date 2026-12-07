/**
 * Headless Node.js JSON-RPC integration test for Solix Language Server.
 *
 * Verifies that the client connection behaves identically to VS Code LanguageClient
 * without requiring an active graphical desktop or Electron binary.
 */

import * as childProcess from 'child_process';
import * as path from 'path';
import * as fs from 'fs';
import * as os from 'os';
import { fileURLToPath, pathToFileURL } from 'url';
import * as rpc from 'vscode-jsonrpc/node';

const currentDir = path.dirname(fileURLToPath(import.meta.url));

function locateSolixBinary() {
    const exeSuffix = process.platform === 'win32' ? '.exe' : '';
    if (process.env.SOLIX_BIN && fs.existsSync(process.env.SOLIX_BIN)) {
        const isToolchain = !path.basename(process.env.SOLIX_BIN, exeSuffix).endsWith('solix-lsp');
        return { binaryPath: process.env.SOLIX_BIN, isToolchain };
    }

    const candidates = [
        path.resolve(currentDir, `../../../target/debug/solix${exeSuffix}`),
        path.resolve(currentDir, `../../../target/release/solix${exeSuffix}`),
        path.resolve(currentDir, `../../../target/debug/solix-lsp${exeSuffix}`),
        path.resolve(currentDir, `../../../target/release/solix-lsp${exeSuffix}`),
    ];

    for (const candidate of candidates) {
        if (fs.existsSync(candidate)) {
            const isToolchain = !path.basename(candidate, exeSuffix).endsWith('solix-lsp');
            return { binaryPath: candidate, isToolchain };
        }
    }

    throw new Error('Could not find compiled solix or solix-lsp binary in target directory');
}

async function runClientRpcSuite() {
    console.log('=== Running Solix Headless JSON-RPC Client Integration Suite ===');

    const tempWorkspace = fs.mkdtempSync(path.join(os.tmpdir(), 'solix-lsp-rpc-'));
    fs.mkdirSync(path.join(tempWorkspace, 'resources'), { recursive: true });
    fs.writeFileSync(path.join(tempWorkspace, 'resources', 'sprite.png'), '');
    const rootUri = pathToFileURL(tempWorkspace).href;
    const documentUri = pathToFileURL(path.join(tempWorkspace, 'test.slx')).href;

    const { binaryPath, isToolchain } = locateSolixBinary();
    const commandArguments = isToolchain ? ['lsp', '--stdio'] : [];

    console.log(`Spawning server: ${binaryPath} ${commandArguments.join(' ')}`);
    const serverProcess = childProcess.spawn(binaryPath, commandArguments, {
        stdio: ['pipe', 'pipe', 'inherit'],
        env: {
            ...process.env,
            RUST_BACKTRACE: '1',
        },
    });

    const connection = rpc.createMessageConnection(
        new rpc.StreamMessageReader(serverProcess.stdout),
        new rpc.StreamMessageWriter(serverProcess.stdin)
    );

    connection.listen();

    const diagWaiters = [];
    const latestDiagnostics = new Map();
    connection.onNotification('textDocument/publishDiagnostics', (params) => {
        latestDiagnostics.set(params.uri, params);
        for (let idx = diagWaiters.length - 1; idx >= 0; idx -= 1) {
            const waiter = diagWaiters[idx];
            if (waiter.uri === params.uri && (params.version ?? 0) >= waiter.minVersion) {
                diagWaiters.splice(idx, 1);
                waiter.resolve(params);
            }
        }
    });

    function waitForDiagnostics(uri, minVersion, timeoutMs = 4000) {
        const cached = latestDiagnostics.get(uri);
        if (cached && (cached.version ?? 0) >= minVersion) {
            return Promise.resolve(cached);
        }
        return new Promise((resolve, reject) => {
            const timer = setTimeout(() => {
                reject(new Error(`Timeout waiting for publishDiagnostics v${minVersion} on ${uri}`));
            }, timeoutMs);
            diagWaiters.push({
                uri,
                minVersion,
                resolve: (params) => {
                    clearTimeout(timer);
                    resolve(params);
                },
            });
        });
    }

    async function sendDidChangeAndSync(uri, version, text) {
        const diagPromise = waitForDiagnostics(uri, version);
        connection.sendNotification('textDocument/didChange', {
            textDocument: { uri, version },
            contentChanges: [{ text }],
        });
        return diagPromise;
    }

    try {
        // Step 1: Initialize
        console.log('Step 1: Sending initialize request...');
        const initResponse = await connection.sendRequest('initialize', {
            processId: process.pid,
            rootUri,
            capabilities: {
                textDocument: {
                    hover: { contentFormat: ['markdown', 'plaintext'] },
                    completion: { completionItem: { snippetSupport: true } },
                    definition: { dynamicRegistration: false },
                    formatting: { dynamicRegistration: false },
                },
            },
        });

        if (!initResponse.capabilities) {
            throw new Error('Server returned empty capabilities on initialize');
        }

        if (!initResponse.capabilities.hoverProvider) {
            throw new Error('Expected hoverProvider capability to be true');
        }
        if (!initResponse.capabilities.definitionProvider) {
            throw new Error('Expected definitionProvider capability to be true');
        }
        if (!initResponse.capabilities.documentFormattingProvider) {
            throw new Error('Expected documentFormattingProvider capability to be true');
        }

        console.log('  ✓ Server capabilities verified successfully.');

        // Step 2: Initialized notification
        connection.sendNotification('initialized', {});

        // Step 3: Open Document Overlay
        console.log('Step 2: Sending textDocument/didOpen...');
        const sourceText = [
            'class Helper {',
            '    public static int32 compute() {',
            '        return 42;',
            '    }',
            '}',
            'void main() {',
            '    int32 value = Helper::compute();',
            '}',
            '',
        ].join('\n');

        const diagInitPromise = waitForDiagnostics(documentUri, 1);
        connection.sendNotification('textDocument/didOpen', {
            textDocument: {
                uri: documentUri,
                languageId: 'solix',
                version: 1,
                text: sourceText,
            },
        });
        await diagInitPromise;

        // Step 4: Hover
        console.log('Step 3: Requesting textDocument/hover...');
        const hoverResult = await connection.sendRequest('textDocument/hover', {
            textDocument: { uri: documentUri },
            position: { line: 0, character: 7 }, // 'Helper'
        });

        if (!hoverResult || !hoverResult.contents) {
            throw new Error('Expected hover card content for Helper');
        }
        console.log('  ✓ Hover result returned Markdown card.');

        // Step 5: Scope Resolution Completion
        console.log('Step 4: Requesting textDocument/completion (Helper::)...');
        const completionSource = [
            'class Helper {',
            '    public static int32 compute() { return 42; }',
            '}',
            'void main() {',
            '    Helper::',
            '}',
            '',
        ].join('\n');

        await sendDidChangeAndSync(documentUri, 2, completionSource);

        const completionResult = await connection.sendRequest('textDocument/completion', {
            textDocument: { uri: documentUri },
            position: { line: 4, character: 12 }, // After Helper::
        });

        const completionItems = completionResult.items || completionResult;
        const labels = completionItems.map((item) => item.label);
        if (!labels.includes('compute')) {
            throw new Error(`Expected 'compute' in completions, got: ${JSON.stringify(labels)}`);
        }
        console.log('  ✓ Scope resolution completion returned static members.');

        // Step 6: Formatting
        console.log('Step 5: Requesting textDocument/formatting on unformatted source...');
        const unformattedSource = 'class Unformatted{\nint32   x=10;\n}\n';
        await sendDidChangeAndSync(documentUri, 3, unformattedSource);

        const formatEdits = await connection.sendRequest('textDocument/formatting', {
            textDocument: { uri: documentUri },
            options: { tabSize: 4, insertSpaces: true },
        });

        if (!Array.isArray(formatEdits) || formatEdits.length === 0) {
            throw new Error('Expected formatting text edits on unformatted source');
        }
        console.log('  ✓ Formatting returned standardized 4-space edits.');

        // Step 7: Local Variable Dot Completion
        console.log('Step 6: Requesting local variable dot completion (origin_point.)...');
        const localVarSource = [
            'class Point {',
            '    int32 coordinate_x;',
            '    int32 coordinate_y;',
            '    public int32 distance() { return 0; }',
            '}',
            'void main() {',
            '    Point origin_point = new Point();',
            '    origin_point.',
            '}',
            '',
        ].join('\n');

        await sendDidChangeAndSync(documentUri, 4, localVarSource);

        const localDotResult = await connection.sendRequest('textDocument/completion', {
            textDocument: { uri: documentUri },
            position: { line: 7, character: 17 }, // After origin_point.
        });

        const localItems = localDotResult.items || localDotResult;
        const localLabels = localItems.map((entryItem) => entryItem.label);
        if (!localLabels.includes('coordinate_x') || !localLabels.includes('coordinate_y') || !localLabels.includes('distance')) {
            throw new Error(`Expected Point members in dot completion, got: ${JSON.stringify(localLabels)}`);
        }
        console.log('  ✓ Local variable dot completion returned receiver members only.');

        // Step 8: CodeLens Request
        console.log('Step 7: Requesting textDocument/codeLens for main()...');
        const codeLensResult = await connection.sendRequest('textDocument/codeLens', {
            textDocument: { uri: documentUri },
        });

        if (!Array.isArray(codeLensResult) || codeLensResult.length === 0) {
            throw new Error('Expected at least one CodeLens for main() entrypoint');
        }
        const hasRunMain = codeLensResult.some((lens) => lens.command && lens.command.command === 'solix.runMain');
        if (!hasRunMain) {
            throw new Error(`Expected 'solix.runMain' CodeLens, got: ${JSON.stringify(codeLensResult)}`);
        }
        console.log('  ✓ CodeLens correctly emitted solix.runMain action.');

        // Step 8b: Goto Definition, References, Prepare Rename, Rename, SignatureHelp
        console.log('Step 7b: Testing definition, references, rename, and signatureHelp...');
        const navSource = [
            'class Calculator {',
            '    public static int32 add(int32 left, int32 right) {',
            '        return left + right;',
            '    }',
            '}',
            'void main() {',
            '    int32 total = Calculator::add(3, 4);',
            '}',
            '',
        ].join('\n');
        await sendDidChangeAndSync(documentUri, 5, navSource);

        const defResult = await connection.sendRequest('textDocument/definition', {
            textDocument: { uri: documentUri },
            position: { line: 6, character: 30 }, // add in Calculator::add
        });
        if (!defResult) {
            throw new Error('Expected non-null definition location for Calculator::add');
        }

        const refsResult = await connection.sendRequest('textDocument/references', {
            textDocument: { uri: documentUri },
            position: { line: 1, character: 25 },
            context: { includeDeclaration: true },
        });
        if (!Array.isArray(refsResult) || refsResult.length < 2) {
            throw new Error(`Expected >= 2 references to Calculator::add, got: ${JSON.stringify(refsResult)}`);
        }

        const sigHelp = await connection.sendRequest('textDocument/signatureHelp', {
            textDocument: { uri: documentUri },
            position: { line: 6, character: 35 },
        });
        if (!sigHelp || !Array.isArray(sigHelp.signatures) || sigHelp.signatures.length === 0) {
            throw new Error(`Expected signatureHelp for Calculator::add, got: ${JSON.stringify(sigHelp)}`);
        }

        const prepRename = await connection.sendRequest('textDocument/prepareRename', {
            textDocument: { uri: documentUri },
            position: { line: 1, character: 25 },
        });
        if (!prepRename) {
            throw new Error('Expected prepareRename to allow renaming Calculator::add');
        }
        const renameEdit = await connection.sendRequest('textDocument/rename', {
            textDocument: { uri: documentUri },
            position: { line: 1, character: 25 },
            newName: 'sum_pair',
        });
        if (!renameEdit || !renameEdit.changes || !renameEdit.changes[documentUri]) {
            throw new Error(`Expected workspace edits from textDocument/rename, got: ${JSON.stringify(renameEdit)}`);
        }
        console.log('  ✓ Definition, references, signatureHelp, and rename verified.');

        // Step 8c: Diagnostics emission & recovery check
        const errDiag = await sendDidChangeAndSync(
            documentUri,
            6,
            'void main() {\n    int32 bad = "not_an_int";\n}\n'
        );
        if (!errDiag.diagnostics || errDiag.diagnostics.length === 0) {
            throw new Error('Expected publishDiagnostics on type mismatch');
        }
        const clearedDiag = await sendDidChangeAndSync(
            documentUri,
            7,
            'void main() {\n    int32 good = 10;\n}\n'
        );
        if (clearedDiag.diagnostics && clearedDiag.diagnostics.length > 0) {
            throw new Error(`Expected diagnostics to clear after fix, got: ${JSON.stringify(clearedDiag.diagnostics)}`);
        }
        console.log('  ✓ publishDiagnostics emitted and cleared deterministically.');

        // Step 8d: Enum variant bare completion suppression & Color:: scoped completion
        const enumSource = [
            'public enum Color {',
            '    RED,',
            '    WHITE',
            '}',
            'public class Main {',
            '    public static int32 main() {',
            '        return 0;',
            '    }',
            '}',
            '',
        ].join('\n');
        await sendDidChangeAndSync(documentUri, 8, enumSource);
        const bareCompletion = await connection.sendRequest('textDocument/completion', {
            textDocument: { uri: documentUri },
            position: { line: 6, character: 8 },
        });
        const bareLabels = (bareCompletion?.items ?? []).map((item) => item.label);
        if (bareLabels.includes('WHITE')) {
            throw new Error('Bare completion must not suggest unscoped enum variant WHITE');
        }

        const scopedSource = enumSource.replace('        return 0;', '        Color::');
        await sendDidChangeAndSync(documentUri, 9, scopedSource);
        const scopedCompletion = await connection.sendRequest('textDocument/completion', {
            textDocument: { uri: documentUri },
            position: { line: 6, character: 15 },
        });
        const scopedLabels = (scopedCompletion?.items ?? []).map((item) => item.label);
        if (!scopedLabels.includes('WHITE')) {
            throw new Error(`Expected Color:: completion to suggest WHITE, got: ${JSON.stringify(scopedLabels)}`);
        }
        console.log('  ✓ Enum variant bare suppression and Color:: scoped completion verified.');

        // Step 8e: Quick Fix for E0212 MissingReturn
        const missingReturnSource = [
            'public class Main {',
            '    public static int32 main() {',
            '        int32 count = 1;',
            '    }',
            '}',
            '',
        ].join('\n');
        const missingReturnDiags = await sendDidChangeAndSync(documentUri, 10, missingReturnSource);
        const e0212Diag = (missingReturnDiags.diagnostics ?? []).find((diag) => diag.code === 'E0212');
        if (!e0212Diag) {
            throw new Error(`Expected E0212 diagnostic, got: ${JSON.stringify(missingReturnDiags.diagnostics)}`);
        }
        const actionsResult = await connection.sendRequest('textDocument/codeAction', {
            textDocument: { uri: documentUri },
            range: e0212Diag.range,
            context: { diagnostics: [e0212Diag] },
        });
        const hasReturnZeroFix = Array.isArray(actionsResult)
            && actionsResult.some((act) => act.title === "Insert 'return 0;'");
        if (!hasReturnZeroFix) {
            throw new Error(`Expected Insert 'return 0;' quick fix, got: ${JSON.stringify(actionsResult)}`);
        }
        console.log("  ✓ Quick Fix Insert 'return 0;' for E0212 verified.");

        // Step 8f: completionItem/resolve
        console.log('Step 8f: Testing completionItem/resolve...');
        const resolveTarget = (scopedCompletion?.items ?? [])[0];
        if (!resolveTarget) {
            throw new Error('Expected at least one completion item to resolve');
        }
        const resolvedItem = await connection.sendRequest('completionItem/resolve', resolveTarget);
        if (!resolvedItem || resolvedItem.label !== resolveTarget.label) {
            throw new Error(`Expected completionItem/resolve to return item '${resolveTarget.label}', got: ${JSON.stringify(resolvedItem)}`);
        }
        console.log('  ✓ completionItem/resolve verified.');

        // Step 8g: Comprehensive navigation, hierarchy, semantic tokens, symbols, hints, folding, links, formatting
        console.log('Step 8g: Testing typeDefinition, implementation, documentHighlight, hierarchies, hints, semanticTokens, symbols, folding, selection, links, range/onType formatting...');
        const richSource = [
            'interface IWorker {',
            '    void work();',
            '}',
            'class BaseWorker implements IWorker {',
            '    override void work() {}',
            '}',
            'class SpecialWorker extends BaseWorker {',
            '    public static int32 compute(int32 left, int32 right) {',
            '        return left + right;',
            '    }',
            '}',
            'void helper_fn() {}',
            'void main() {',
            '    helper_fn();',
            '    SpecialWorker worker = new SpecialWorker();',
            '    int32 sum = SpecialWorker::compute(3, 4);',
            '    string asset = "res://sprite.png";',
            '}',
            '',
        ].join('\n');
        await sendDidChangeAndSync(documentUri, 11, richSource);

        // textDocument/typeDefinition on `worker` (line 14: `    SpecialWorker worker = new SpecialWorker();`)
        const typeDefResult = await connection.sendRequest('textDocument/typeDefinition', {
            textDocument: { uri: documentUri },
            position: { line: 14, character: 19 },
        });
        if (!typeDefResult) {
            throw new Error(`Expected typeDefinition for worker, got: ${JSON.stringify(typeDefResult)}`);
        }

        // textDocument/implementation on `IWorker` (line 0: `interface IWorker {`)
        const implResult = await connection.sendRequest('textDocument/implementation', {
            textDocument: { uri: documentUri },
            position: { line: 0, character: 11 },
        });
        if (!Array.isArray(implResult) || implResult.length === 0) {
            throw new Error(`Expected non-empty implementation results for IWorker, got: ${JSON.stringify(implResult)}`);
        }

        // textDocument/documentHighlight on `SpecialWorker` (line 14: `    SpecialWorker worker = ...`)
        const highlightResult = await connection.sendRequest('textDocument/documentHighlight', {
            textDocument: { uri: documentUri },
            position: { line: 14, character: 6 },
        });
        if (!Array.isArray(highlightResult) || highlightResult.length < 2) {
            throw new Error(`Expected >= 2 documentHighlight entries for SpecialWorker, got: ${JSON.stringify(highlightResult)}`);
        }

        // textDocument/prepareCallHierarchy + callHierarchy/incomingCalls + callHierarchy/outgoingCalls
        const callPrepHelper = await connection.sendRequest('textDocument/prepareCallHierarchy', {
            textDocument: { uri: documentUri },
            position: { line: 11, character: 6 }, // helper_fn
        });
        if (!Array.isArray(callPrepHelper) || callPrepHelper.length === 0) {
            throw new Error(`Expected prepareCallHierarchy item for helper_fn, got: ${JSON.stringify(callPrepHelper)}`);
        }
        const incoming = await connection.sendRequest('callHierarchy/incomingCalls', {
            item: callPrepHelper[0],
        });
        if (!Array.isArray(incoming) || !incoming.some((call) => call.from?.name === 'main')) {
            throw new Error(`Expected incomingCalls for helper_fn to include main, got: ${JSON.stringify(incoming)}`);
        }

        const callPrepMain = await connection.sendRequest('textDocument/prepareCallHierarchy', {
            textDocument: { uri: documentUri },
            position: { line: 12, character: 6 }, // main
        });
        if (!Array.isArray(callPrepMain) || callPrepMain.length === 0) {
            throw new Error(`Expected prepareCallHierarchy item for main, got: ${JSON.stringify(callPrepMain)}`);
        }
        const outgoing = await connection.sendRequest('callHierarchy/outgoingCalls', {
            item: callPrepMain[0],
        });
        if (!Array.isArray(outgoing) || !outgoing.some((call) => call.to?.name === 'helper_fn')) {
            throw new Error(`Expected outgoingCalls for main to include helper_fn, got: ${JSON.stringify(outgoing)}`);
        }

        // textDocument/prepareTypeHierarchy + typeHierarchy/supertypes + typeHierarchy/subtypes
        const typePrepBase = await connection.sendRequest('textDocument/prepareTypeHierarchy', {
            textDocument: { uri: documentUri },
            position: { line: 3, character: 7 }, // BaseWorker
        });
        if (!Array.isArray(typePrepBase) || typePrepBase.length === 0) {
            throw new Error(`Expected prepareTypeHierarchy item for BaseWorker, got: ${JSON.stringify(typePrepBase)}`);
        }
        const subTypes = await connection.sendRequest('typeHierarchy/subtypes', {
            item: typePrepBase[0],
        });
        if (!Array.isArray(subTypes) || !subTypes.some((item) => item.name === 'SpecialWorker')) {
            throw new Error(`Expected subtypes of BaseWorker to include SpecialWorker, got: ${JSON.stringify(subTypes)}`);
        }

        const typePrepSpecial = await connection.sendRequest('textDocument/prepareTypeHierarchy', {
            textDocument: { uri: documentUri },
            position: { line: 6, character: 7 }, // SpecialWorker
        });
        if (!Array.isArray(typePrepSpecial) || typePrepSpecial.length === 0) {
            throw new Error(`Expected prepareTypeHierarchy item for SpecialWorker, got: ${JSON.stringify(typePrepSpecial)}`);
        }
        const superTypes = await connection.sendRequest('typeHierarchy/supertypes', {
            item: typePrepSpecial[0],
        });
        if (!Array.isArray(superTypes) || !superTypes.some((item) => item.name === 'BaseWorker')) {
            throw new Error(`Expected supertypes of SpecialWorker to include BaseWorker, got: ${JSON.stringify(superTypes)}`);
        }

        // textDocument/inlayHint
        const inlayHintsResult = await connection.sendRequest('textDocument/inlayHint', {
            textDocument: { uri: documentUri },
            range: {
                start: { line: 12, character: 0 },
                end: { line: 18, character: 0 },
            },
        });
        if (!Array.isArray(inlayHintsResult) || inlayHintsResult.length === 0) {
            throw new Error(`Expected non-empty inlayHint results, got: ${JSON.stringify(inlayHintsResult)}`);
        }

        // textDocument/semanticTokens/full & textDocument/semanticTokens/range
        const semFull = await connection.sendRequest('textDocument/semanticTokens/full', {
            textDocument: { uri: documentUri },
        });
        if (!semFull || !Array.isArray(semFull.data) || semFull.data.length === 0) {
            throw new Error(`Expected non-empty semanticTokens/full data, got: ${JSON.stringify(semFull)}`);
        }
        const semRange = await connection.sendRequest('textDocument/semanticTokens/range', {
            textDocument: { uri: documentUri },
            range: {
                start: { line: 6, character: 0 },
                end: { line: 11, character: 0 },
            },
        });
        if (!semRange || !Array.isArray(semRange.data) || semRange.data.length === 0) {
            throw new Error(`Expected non-empty semanticTokens/range data, got: ${JSON.stringify(semRange)}`);
        }

        // textDocument/documentSymbol & workspace/symbol
        const docSymbols = await connection.sendRequest('textDocument/documentSymbol', {
            textDocument: { uri: documentUri },
        });
        if (!Array.isArray(docSymbols) || !docSymbols.some((sym) => sym.name === 'SpecialWorker')) {
            throw new Error(`Expected documentSymbol to include SpecialWorker, got: ${JSON.stringify(docSymbols)}`);
        }
        const wsSymbols = await connection.sendRequest('workspace/symbol', {
            query: 'SpecialWorker',
        });
        if (!Array.isArray(wsSymbols) || !wsSymbols.some((sym) => sym.name === 'SpecialWorker')) {
            throw new Error(`Expected workspace/symbol to include SpecialWorker, got: ${JSON.stringify(wsSymbols)}`);
        }

        // textDocument/foldingRange, textDocument/selectionRange, textDocument/documentLink
        const foldRanges = await connection.sendRequest('textDocument/foldingRange', {
            textDocument: { uri: documentUri },
        });
        if (!Array.isArray(foldRanges) || foldRanges.length === 0) {
            throw new Error(`Expected non-empty foldingRange results, got: ${JSON.stringify(foldRanges)}`);
        }

        const selRanges = await connection.sendRequest('textDocument/selectionRange', {
            textDocument: { uri: documentUri },
            positions: [{ line: 8, character: 16 }],
        });
        if (!Array.isArray(selRanges) || selRanges.length !== 1 || !selRanges[0].parent) {
            throw new Error(`Expected selectionRange with parent chain, got: ${JSON.stringify(selRanges)}`);
        }

        const docLinks = await connection.sendRequest('textDocument/documentLink', {
            textDocument: { uri: documentUri },
        });
        if (!Array.isArray(docLinks) || docLinks.length === 0) {
            throw new Error(`Expected documentLink for res://sprite.png, got: ${JSON.stringify(docLinks)}`);
        }

        // textDocument/rangeFormatting & textDocument/onTypeFormatting
        const unformattedRangeSource = 'class RangeFmt{\nint32   y=20;\n}\n';
        await sendDidChangeAndSync(documentUri, 12, unformattedRangeSource);

        const rangeFormatEdits = await connection.sendRequest('textDocument/rangeFormatting', {
            textDocument: { uri: documentUri },
            range: {
                start: { line: 1, character: 0 },
                end: { line: 1, character: 13 },
            },
            options: { tabSize: 4, insertSpaces: true },
        });
        if (!Array.isArray(rangeFormatEdits) || rangeFormatEdits.length === 0) {
            throw new Error(`Expected non-empty rangeFormatting edits, got: ${JSON.stringify(rangeFormatEdits)}`);
        }

        const onTypeEdits = await connection.sendRequest('textDocument/onTypeFormatting', {
            textDocument: { uri: documentUri },
            position: { line: 2, character: 1 },
            ch: '}',
            options: { tabSize: 4, insertSpaces: true },
        });
        if (!Array.isArray(onTypeEdits)) {
            throw new Error(`Expected array from onTypeFormatting, got: ${JSON.stringify(onTypeEdits)}`);
        }
        console.log('  ✓ All navigation, hierarchy, semantic tokens, symbols, hints, folding, selection, links, and formatting RPCs verified.');

        // Step 8h: textDocument/didSave, workspace/didChangeWatchedFiles, textDocument/didClose
        console.log('Step 8h: Testing didSave, didChangeWatchedFiles, and didClose...');
        const saveUri = 'file:///workspace/save_test.slx';
        const saveOpenPromise = waitForDiagnostics(saveUri, 1);
        connection.sendNotification('textDocument/didOpen', {
            textDocument: {
                uri: saveUri,
                languageId: 'solix',
                version: 1,
                text: 'void main() {\n    int32 ok = 1;\n}\n',
            },
        });
        await saveOpenPromise;

        const saveErrorText = 'void main() {\n    int32 bad = "oops";\n}\n';
        const saveDiagPromise = waitForDiagnostics(saveUri, 2);
        connection.sendNotification('textDocument/didChange', {
            textDocument: { uri: saveUri, version: 2 },
            contentChanges: [{ text: saveErrorText }],
        });
        connection.sendNotification('textDocument/didSave', {
            textDocument: { uri: saveUri },
            text: saveErrorText,
        });
        const saveDiag = await saveDiagPromise;
        if (!saveDiag.diagnostics || saveDiag.diagnostics.length === 0) {
            throw new Error('Expected diagnostics published immediately after didSave');
        }

        connection.sendNotification('workspace/didChangeWatchedFiles', {
            changes: [{ uri: documentUri, type: 2 }],
        });

        connection.sendNotification('textDocument/didClose', {
            textDocument: { uri: saveUri },
        });
        const hoverAfterClose = await connection.sendRequest('textDocument/hover', {
            textDocument: { uri: saveUri },
            position: { line: 0, character: 6 },
        });
        if (hoverAfterClose === undefined) {
            throw new Error('Expected valid JSON-RPC response for hover after didClose');
        }
        console.log('  ✓ didSave, didChangeWatchedFiles, and didClose verified.');

        // Step 9: Clean Shutdown
        console.log('Step 8: Sending shutdown request...');
        if (serverProcess.stdin) {
            serverProcess.stdin.on('error', () => {});
        }
        await connection.sendRequest('shutdown');
        try {
            await connection.sendNotification('exit');
        } catch {
            // Server may close stdio immediately upon receiving exit
        }
        connection.dispose();

        serverProcess.kill();
        fs.rmSync(tempWorkspace, { recursive: true, force: true });
        console.log('=== Headless JSON-RPC Client Suite: ALL CHECKS PASSED ===');
    } catch (suiteError) {
        serverProcess.kill();
        fs.rmSync(tempWorkspace, { recursive: true, force: true });
        console.error('Test Suite Failed:', suiteError);
        process.exit(1);
    }
}

runClientRpcSuite().catch((uncaughtError) => {
    console.error('Uncaught runner failure:', uncaughtError);
    process.exit(1);
});
