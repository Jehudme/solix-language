import * as assert from 'assert';
import * as fs from 'fs';
import * as path from 'path';
import * as vscode from 'vscode';
import { SolixDebugConfigurationProvider } from '../../src/debug';

async function waitFor<T>(
    description: string,
    predicate: () => Promise<T | undefined> | T | undefined,
    timeoutMs: number = 15000,
    intervalMs: number = 200
): Promise<T> {
    const deadline = Date.now() + timeoutMs;
    let lastError: unknown;
    while (Date.now() < deadline) {
        try {
            const result = await predicate();
            if (result !== undefined) {
                return result;
            }
        } catch (err) {
            lastError = err;
        }
        await new Promise((resolve) => setTimeout(resolve, intervalMs));
    }
    const suffix = lastError ? ` (last error: ${String(lastError)})` : '';
    throw new Error(`Timed out after ${timeoutMs}ms waiting for: ${description}${suffix}`);
}

function getCompletionLabel(item: vscode.CompletionItem): string {
    return typeof item.label === 'string' ? item.label : item.label.label;
}

function diagnosticCodeString(diag: vscode.Diagnostic): string {
    if (typeof diag.code === 'string' || typeof diag.code === 'number') {
        return String(diag.code);
    }
    if (diag.code && typeof diag.code === 'object' && 'value' in diag.code) {
        return String(diag.code.value);
    }
    return '';
}

async function replaceDocumentText(editor: vscode.TextEditor, newText: string): Promise<void> {
    const fullRange = new vscode.Range(
        editor.document.positionAt(0),
        editor.document.positionAt(editor.document.getText().length)
    );
    const applied = await editor.edit((editBuilder) => {
        editBuilder.replace(fullRange, newText);
    });
    assert.strictEqual(applied, true, 'Expected TextEditor.edit to succeed');
}

export async function runSuite(): Promise<void> {
    console.log('1. Verifying extension activation and all 10 contributed commands...');
    const extension = vscode.extensions.getExtension('solix.solix');
    assert.ok(extension, 'Expected solix.solix extension to be discovered by VS Code');
    if (!extension.isActive) {
        await extension.activate();
    }
    assert.strictEqual(extension.isActive, true, 'Expected solix extension to activate cleanly');

    const registeredCommands = await vscode.commands.getCommands(true);
    const expectedCommands = [
        'solix.runMain',
        'solix.debugMain',
        'solix.runTest',
        'solix.debugTest',
        'solix.buildProject',
        'solix.syncPackages',
        'solix.showDisassembly',
        'solix.showSynthesizedApi',
        'solix.selectProfile',
        'solix.restartServer',
    ];
    for (const expectedCommand of expectedCommands) {
        assert.ok(
            registeredCommands.includes(expectedCommand),
            `Expected ${expectedCommand} to be registered in VS Code command registry`
        );
    }
    console.log('  ✓ Extension activation and all 10 commands verified.');

    // Locate multi-file workspace
    const workspaceFolder = vscode.workspace.workspaceFolders?.[0];
    assert.ok(workspaceFolder, 'Expected an open multi-file Solix workspace folder');
    const workspaceRoot = workspaceFolder.uri.fsPath;
    const mainUri = vscode.Uri.file(path.join(workspaceRoot, 'src', 'main.slx'));
    const helperUri = vscode.Uri.file(path.join(workspaceRoot, 'src', 'helper.slx'));
    assert.ok(fs.existsSync(mainUri.fsPath), 'Expected src/main.slx to exist');
    assert.ok(fs.existsSync(helperUri.fsPath), 'Expected src/helper.slx to exist');

    const mainDoc = await vscode.workspace.openTextDocument(mainUri);
    const editor = await vscode.window.showTextDocument(mainDoc);
    const originalMainText = mainDoc.getText();

    // 2. Verify Goto Definition across files (main.slx -> helper.slx)
    console.log('2. Verifying cross-file executeDefinitionProvider & openTextDocument...');
    const computeOffset = originalMainText.indexOf('compute(');
    assert.ok(computeOffset >= 0, 'Expected compute( in src/main.slx');
    const computePos = mainDoc.positionAt(computeOffset + 2);

    const defLocations = await waitFor(
        'executeDefinitionProvider for Helper::compute',
        async () => {
            const res = await vscode.commands.executeCommand<Array<vscode.Location | vscode.LocationLink>>(
                'vscode.executeDefinitionProvider',
                mainUri,
                computePos
            );
            return res && res.length > 0 ? res : undefined;
        }
    );

    const firstDef = defLocations[0];
    const targetUri = 'targetUri' in firstDef ? firstDef.targetUri : firstDef.uri;
    assert.ok(
        targetUri.fsPath.endsWith(path.join('src', 'helper.slx')),
        `Expected definition URI to point to src/helper.slx, got ${targetUri.fsPath}`
    );
    const targetDoc = await vscode.workspace.openTextDocument(targetUri);
    assert.ok(
        targetDoc.getText().includes('public static int32 compute'),
        'Expected opened definition document to contain compute implementation'
    );
    console.log('  ✓ Definition provider and openTextDocument verified with zero file-not-found errors.');

    // 3. Verify Completion Provider returns real symbols & zero @ctor leaks
    console.log('3. Verifying executeCompletionItemProvider (Helper:: and helper.)...');
    const scopedProbeSource = [
        'public class Main {',
        '    public static int32 main() {',
        '        Helper helper = new Helper(21);',
        '        int32 val = Helper::',
        '        return helper.get_value();',
        '    }',
        '}',
        '',
    ].join('\n');
    await replaceDocumentText(editor, scopedProbeSource);

    const scopeCursorOffset = scopedProbeSource.indexOf('Helper::') + 'Helper::'.length;
    const scopeCursorPos = editor.document.positionAt(scopeCursorOffset);
    const scopeCompletions = await waitFor(
        'executeCompletionItemProvider for Helper::',
        async () => {
            const list = await vscode.commands.executeCommand<vscode.CompletionList>(
                'vscode.executeCompletionItemProvider',
                mainUri,
                scopeCursorPos
            );
            if (!list || list.items.length === 0) {
                return undefined;
            }
            const labels = list.items.map(getCompletionLabel);
            return labels.includes('compute') ? list.items : undefined;
        }
    );
    for (const item of scopeCompletions) {
        const label = getCompletionLabel(item);
        assert.ok(!label.includes('@ctor'), `Completion leaked internal @ctor symbol: ${label}`);
    }

    const dotProbeSource = [
        'public class Main {',
        '    public static int32 main() {',
        '        Helper helper = new Helper(21);',
        '        int32 val = helper.',
        '        return 0;',
        '    }',
        '}',
        '',
    ].join('\n');
    await replaceDocumentText(editor, dotProbeSource);

    const dotCursorOffset = dotProbeSource.indexOf('helper.') + 'helper.'.length;
    const dotCursorPos = editor.document.positionAt(dotCursorOffset);
    const dotCompletions = await waitFor(
        'executeCompletionItemProvider for helper.',
        async () => {
            const list = await vscode.commands.executeCommand<vscode.CompletionList>(
                'vscode.executeCompletionItemProvider',
                mainUri,
                dotCursorPos
            );
            if (!list || list.items.length === 0) {
                return undefined;
            }
            const labels = list.items.map(getCompletionLabel);
            return labels.includes('get_value') ? list.items : undefined;
        }
    );
    for (const item of dotCompletions) {
        const label = getCompletionLabel(item);
        assert.ok(!label.includes('@ctor'), `Dot completion leaked internal @ctor symbol: ${label}`);
    }
    console.log('  ✓ Completion provider returned real symbols with zero @ctor leaks.');

    // 4. Verify live diagnostic squiggles + Quick Fix execution
    console.log('4. Verifying live diagnostics and Quick Fix execution...');
    const missingReturnSource = [
        'public class Main {',
        '    public static int32 main() {',
        '        int32 count = 1;',
        '    }',
        '}',
        '',
    ].join('\n');
    await replaceDocumentText(editor, missingReturnSource);

    const e0212Diagnostic = await waitFor(
        'E0212 diagnostic in vscode.languages.getDiagnostics',
        () => {
            const diags = vscode.languages.getDiagnostics(mainUri);
            return diags.find((diag) => diagnosticCodeString(diag) === 'E0212');
        }
    );
    assert.strictEqual(
        e0212Diagnostic.severity,
        vscode.DiagnosticSeverity.Error,
        'Expected E0212 diagnostic to have Error severity'
    );

    const codeActions = await waitFor(
        "Quick Fix code action for E0212 (Insert 'return 0;')",
        async () => {
            const actions = await vscode.commands.executeCommand<vscode.CodeAction[]>(
                'vscode.executeCodeActionProvider',
                mainUri,
                e0212Diagnostic.range,
                vscode.CodeActionKind.QuickFix.value
            );
            if (!actions || actions.length === 0) {
                return undefined;
            }
            return actions.some((act) => act.title === "Insert 'return 0;'") ? actions : undefined;
        }
    );

    const returnZeroAction = codeActions.find((act) => act.title === "Insert 'return 0;'");
    assert.ok(returnZeroAction, "Expected Insert 'return 0;' quick fix action");
    assert.ok(returnZeroAction.edit, 'Expected quick fix action to carry a WorkspaceEdit');

    const editApplied = await vscode.workspace.applyEdit(returnZeroAction.edit);
    assert.strictEqual(editApplied, true, 'Expected WorkspaceEdit from quick fix to apply cleanly');
    if (returnZeroAction.command) {
        await vscode.commands.executeCommand(
            returnZeroAction.command.command,
            ...(returnZeroAction.command.arguments ?? [])
        );
    }

    assert.ok(
        editor.document.getText().includes('return 0;'),
        `Expected live TextEditor buffer to contain 'return 0;' after quick fix, got:\n${editor.document.getText()}`
    );

    await waitFor('diagnostics to clear after applying quick fix', () => {
        const diags = vscode.languages.getDiagnostics(mainUri);
        const remainingErrors = diags.filter((d) => d.severity === vscode.DiagnosticSeverity.Error);
        return remainingErrors.length === 0 ? true : undefined;
    });

    // Restore original main.slx before task/debug checks
    await replaceDocumentText(editor, originalMainText);
    await editor.document.save();
    console.log('  ✓ Live diagnostics and Quick Fix mutation/clearing verified.');

    // 5. Verify Tasks & Run/Debug Test profile selection
    console.log('5. Verifying Tasks and Debug profile selection...');
    const solixTasks = await vscode.tasks.fetchTasks({ type: 'solix' });
    assert.ok(solixTasks.length >= 4, `Expected at least 4 solix tasks, got ${solixTasks.length}`);

    const buildDebugTask = solixTasks.find((t) => t.name === 'solix build --debug');
    const buildReleaseTask = solixTasks.find((t) => t.name === 'solix build --release');
    const buildTestTask = solixTasks.find((t) => t.name === 'solix build --test');
    const runTask = solixTasks.find((t) => t.name === 'solix run');

    assert.ok(buildDebugTask, 'Expected solix build --debug task');
    assert.strictEqual(buildDebugTask.group, vscode.TaskGroup.Build);
    assert.ok(buildReleaseTask, 'Expected solix build --release task');
    assert.strictEqual(buildReleaseTask.group, vscode.TaskGroup.Build);
    assert.ok(buildTestTask, 'Expected solix build --test task');
    assert.strictEqual(buildTestTask.group, vscode.TaskGroup.Test);
    assert.deepStrictEqual(buildTestTask.definition.args, ['--test']);
    assert.ok(runTask, 'Expected solix run task');

    const solixBinary =
        process.env.SOLIX_BIN ||
        vscode.workspace.getConfiguration('solix').get<string>('toolchain.path') ||
        'solix';
    const debugConfigProvider = new SolixDebugConfigurationProvider(solixBinary);

    const resolvedTestConfig = await debugConfigProvider.resolveDebugConfiguration(workspaceFolder, {
        type: 'solix',
        name: 'Debug Solix Test',
        request: 'launch',
        program: workspaceRoot,
        testMode: true,
    });
    assert.ok(resolvedTestConfig, 'Expected resolved test debug configuration');
    assert.ok(
        String(resolvedTestConfig.program).endsWith(path.join('build', 'test', 'e2e_sample.slxp')),
        `Expected testMode=true to select test profile artifact, got ${resolvedTestConfig.program}`
    );

    const resolvedDebugConfig = await debugConfigProvider.resolveDebugConfiguration(workspaceFolder, {
        type: 'solix',
        name: 'Debug Solix Main',
        request: 'launch',
        program: workspaceRoot,
        testMode: false,
    });
    assert.ok(resolvedDebugConfig, 'Expected resolved debug configuration');
    assert.ok(
        String(resolvedDebugConfig.program).endsWith(path.join('build', 'debug', 'e2e_sample.slxp')),
        `Expected testMode=false to select debug profile artifact, got ${resolvedDebugConfig.program}`
    );
    console.log('  ✓ Tasks and Run/Debug Test profile selection verified.');
}
