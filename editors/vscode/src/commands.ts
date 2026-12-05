import * as vscode from 'vscode';
import * as childProcess from 'child_process';
import * as path from 'path';
import * as fs from 'fs';
import * as os from 'os';
import * as util from 'util';
import { LanguageClient } from 'vscode-languageclient/node';
import {
    buildProfileCommandArgs,
    collectSolixSourcesRecursive,
    findProjectRoot,
    ManifestProfileEntry,
    parseManifestProfiles,
    resolveArtifactPath,
    resolveManifestFile,
} from './manifest';

const execFileAsync = util.promisify(childProcess.execFile);

let activeBuildProfile = 'debug';
let profileStatusBarItem: vscode.StatusBarItem | undefined;

export type TerminalShellKind = 'powershell' | 'cmd' | 'posix';

export function detectTerminalShellKind(
    shellPath: string | undefined = vscode.env?.shell,
    platform: NodeJS.Platform = process.platform
): TerminalShellKind {
    const normalized = (shellPath ?? '').trim().toLowerCase();
    if (normalized) {
        if (normalized.includes('powershell') || normalized.includes('pwsh')) {
            return 'powershell';
        }
        if (
            normalized.endsWith('cmd.exe') ||
            normalized.endsWith('\\cmd') ||
            normalized.endsWith('/cmd') ||
            normalized === 'cmd'
        ) {
            return 'cmd';
        }
        return 'posix';
    }
    return platform === 'win32' ? 'powershell' : 'posix';
}

export function formatShellChainedCommands(
    commands: Array<{ executable: string; args: string }>,
    shellKind: TerminalShellKind,
    projectRoot?: string
): string {
    if (shellKind === 'powershell') {
        const segments: string[] = [];
        if (projectRoot) {
            segments.push(`Set-Location -LiteralPath "${projectRoot}"`);
        }
        for (const cmd of commands) {
            const invocation = `& "${cmd.executable}" ${cmd.args}`.trim();
            if (segments.length === 0) {
                segments.push(invocation);
            } else {
                segments.push(`if ($?) { ${invocation} }`);
            }
        }
        return segments.join('; ');
    }

    const segments: string[] = [];
    if (projectRoot) {
        segments.push(shellKind === 'cmd' ? `cd /d "${projectRoot}"` : `cd "${projectRoot}"`);
    }
    for (const cmd of commands) {
        segments.push(`"${cmd.executable}" ${cmd.args}`.trim());
    }
    return segments.join(' && ');
}

export function getActiveBuildProfile(): string {
    return activeBuildProfile;
}

function loadActiveProjectProfiles(): ManifestProfileEntry[] {
    const activeUri = vscode.window.activeTextEditor?.document.uri;
    const workspaceRoot = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    const searchStart = activeUri?.fsPath || workspaceRoot;
    if (searchStart) {
        const projectRoot = findProjectRoot(searchStart);
        if (projectRoot) {
            const manifestPath = resolveManifestFile(projectRoot);
            if (manifestPath && fs.existsSync(manifestPath)) {
                try {
                    const content = fs.readFileSync(manifestPath, 'utf8');
                    const isYaml = manifestPath.endsWith('.yaml') || manifestPath.endsWith('.yml');
                    return parseManifestProfiles(content, isYaml);
                } catch {
                    // Fall back to defaults below
                }
            }
        }
    }
    return parseManifestProfiles('', true);
}

/**
 * Reads the package name defined in manifest.yaml or manifest.toml.
 */
function readPackageName(projectRoot: string): string {
    const manifestPath = resolveManifestFile(projectRoot);
    if (!manifestPath) {
        return path.basename(projectRoot);
    }
    try {
        const manifestContent = fs.readFileSync(manifestPath, 'utf8');
        if (manifestPath.endsWith('.yaml') || manifestPath.endsWith('.yml')) {
            const yamlMatch = manifestContent.match(/^configuration:\s*\r?\n(?:\s+.*\r?\n)*?\s+name:\s*["']?([^\s'"#]+)["']?/m);
            if (yamlMatch && yamlMatch[1]) {
                return yamlMatch[1].trim();
            }
        }
        const nameMatch = manifestContent.match(/(?:\[configuration\]|\[info\]|\[package\])[^[]*?name\s*=\s*["']([^"']+)["']/s);
        if (nameMatch && nameMatch[1]) {
            return nameMatch[1].trim();
        }
    } catch {
        // Fall back to directory basename
    }
    return path.basename(projectRoot);
}

/**
 * Extracts declared dependencies from manifest.yaml or manifest.toml content as "name@version" pairs.
 */
function parseManifestDependencies(manifestContent: string, isYaml: boolean = false): string[] {
    const dependencies: string[] = [];
    if (isYaml) {
        const lines = manifestContent.split(/\r?\n/);
        let depsIndent = -1;
        let currentDepName: string | undefined;
        let currentDepVersion = '*';
        let currentDepProfile = '';
        const flushDep = () => {
            if (currentDepName) {
                const suffix = currentDepProfile ? `#${currentDepProfile}` : '';
                dependencies.push(`${currentDepName}@${currentDepVersion}${suffix}`);
                currentDepName = undefined;
                currentDepVersion = '*';
                currentDepProfile = '';
            }
        };
        for (const rawLine of lines) {
            const trimmed = rawLine.trim();
            if (!trimmed || trimmed.startsWith('#')) {
                continue;
            }
            const indent = rawLine.length - rawLine.trimStart().length;
            if (depsIndent >= 0 && indent <= depsIndent) {
                flushDep();
                depsIndent = -1;
            }
            if (trimmed === 'dependencies:') {
                depsIndent = indent;
                continue;
            }
            if (depsIndent >= 0) {
                if (indent === depsIndent + 2 && trimmed.endsWith(':')) {
                    flushDep();
                    currentDepName = trimmed.slice(0, -1).trim();
                } else if (currentDepName && indent >= depsIndent + 4) {
                    const kvMatch = trimmed.match(/^([a-zA-Z0-9_]+)\s*:\s*["']?([^"'\s#]+)["']?/);
                    if (kvMatch && kvMatch[1] === 'version') {
                        currentDepVersion = kvMatch[2];
                    } else if (kvMatch && kvMatch[1] === 'profile') {
                        currentDepProfile = kvMatch[2];
                    }
                }
            }
        }
        flushDep();
        return dependencies;
    }

    const depsRegex = /(?:\[dependencies\]|\[profiles\.[^\]]+\.dependencies\])([\s\S]*?)(?:\[|$)/g;
    let depsMatch: RegExpExecArray | null;
    while ((depsMatch = depsRegex.exec(manifestContent)) !== null) {
        if (depsMatch[1]) {
            const lines = depsMatch[1].split('\n');
            for (const line of lines) {
                const trimmedLine = line.trim();
                if (!trimmedLine || trimmedLine.startsWith('#')) {
                    continue;
                }
                const tableMatch = trimmedLine.match(/^([a-zA-Z0-9_\-\.]+)\s*=\s*\{([^}]+)\}/);
                if (tableMatch && tableMatch[1] && tableMatch[2]) {
                    const dependencyName = tableMatch[1];
                    const tableBody = tableMatch[2];
                    const versionMatch = tableBody.match(/version\s*=\s*["']([^"']+)["']/);
                    const profileMatch = tableBody.match(/profile\s*=\s*["']([^"']+)["']/);
                    if (versionMatch && versionMatch[1]) {
                        const dependencyVersion = versionMatch[1];
                        if (profileMatch && profileMatch[1]) {
                            dependencies.push(`${dependencyName}@${dependencyVersion}#${profileMatch[1]}`);
                        } else {
                            dependencies.push(`${dependencyName}@${dependencyVersion}`);
                        }
                    }
                }
            }
        }
    }
    return dependencies;
}

/**
 * Extracts canonical entry point symbol from manifest.yaml or manifest.toml if specified.
 */
function parseManifestEntryPoint(manifestContent: string): string | undefined {
    const yamlEntryMatch = manifestContent.match(/^\s+entrypoint\s*:\s*["']?([^\s'"#]+)["']?/m);
    if (yamlEntryMatch && yamlEntryMatch[1]) {
        return yamlEntryMatch[1].trim();
    }
    const profileEntryMatch = manifestContent.match(/entrypoint\s*=\s*["']([^"']+)["']/);
    if (profileEntryMatch && profileEntryMatch[1]) {
        return profileEntryMatch[1].trim();
    }
    const legacyEntryMatch = manifestContent.match(/\[entrypoints\][\s\S]*?main\s*=\s*["']([^"']+)["']/);
    return legacyEntryMatch && legacyEntryMatch[1] ? legacyEntryMatch[1].trim() : undefined;
}

/**
 * Resolves a target document URI from CodeLens arguments or active text editor.
 */
function resolveTargetUri(documentArgument?: string | vscode.Uri): vscode.Uri | undefined {
    if (typeof documentArgument === 'string') {
        try {
            return vscode.Uri.parse(documentArgument);
        } catch {
            return undefined;
        }
    } else if (documentArgument instanceof vscode.Uri) {
        return documentArgument;
    }
    return vscode.window.activeTextEditor?.document.uri;
}

/**
 * Text document content provider displaying synthesized read-only virtual buffers.
 */
class VirtualContentProvider implements vscode.TextDocumentContentProvider {
    private readonly onDidChangeEmitter = new vscode.EventEmitter<vscode.Uri>();
    public readonly onDidChange = this.onDidChangeEmitter.event;

    constructor(
        private readonly commandFlag: string,
        private readonly solixBinaryPath: string,
        private readonly languageClient?: LanguageClient
    ) {}

    public async provideTextDocumentContent(documentUri: vscode.Uri): Promise<string> {
        if (
            documentUri.scheme === 'solix-api' &&
            this.languageClient &&
            !documentUri.path.endsWith('.api.slx')
        ) {
            try {
                const virtualText = await this.languageClient.sendRequest<string | null>(
                    'solix/virtualContent',
                    { uri: documentUri.toString() }
                );
                if (typeof virtualText === 'string') {
                    return virtualText;
                }
            } catch {
                // Fall back to CLI inspection below
            }
        }
        let sourceFilePath = documentUri.fsPath;
        if (sourceFilePath.endsWith('.slxdasm')) {
            sourceFilePath = sourceFilePath.slice(0, -'.slxdasm'.length);
        } else if (sourceFilePath.endsWith('.api.slx')) {
            sourceFilePath = sourceFilePath.slice(0, -'.api.slx'.length);
        }

        // If the target is a Solix source file (.slx), compile it to an isolated temp binary container first
        let inspectionTarget = sourceFilePath;
        let temporaryDirectory: string | undefined;
        let temporaryBinaryPath: string | undefined;

        try {
            if (sourceFilePath.endsWith('.slx')) {
                temporaryDirectory = fs.mkdtempSync(path.join(os.tmpdir(), 'solix_inspect_'));
                temporaryBinaryPath = path.join(temporaryDirectory, 'inspect.slxb');

                try {
                    const projectRoot = findProjectRoot(sourceFilePath);
                    let compilationSources = [sourceFilePath];
                    const extraArguments: string[] = [];

                    if (projectRoot) {
                        const manifestPath = resolveManifestFile(projectRoot);
                        if (manifestPath && fs.existsSync(manifestPath)) {
                            try {
                                const manifestContent = fs.readFileSync(manifestPath, 'utf8');
                                const isYaml = manifestPath.endsWith('.yaml') || manifestPath.endsWith('.yml');
                                const dependencies = parseManifestDependencies(manifestContent, isYaml);
                                for (const dependency of dependencies) {
                                    extraArguments.push('--deps', dependency);
                                }
                                const entryPoint = parseManifestEntryPoint(manifestContent);
                                if (entryPoint) {
                                    extraArguments.push('--entry', entryPoint);
                                }
                            } catch {
                                // Ignore manifest parse errors
                            }
                        }

                        const sourceDirectory = path.join(projectRoot, 'src');
                        const discoveredFiles = collectSolixSourcesRecursive(sourceDirectory);
                        if (discoveredFiles.length > 0) {
                            compilationSources = discoveredFiles;
                        }
                    }

                    await execFileAsync(
                        this.solixBinaryPath,
                        ['compile', ...compilationSources, ...extraArguments, '-o', temporaryBinaryPath],
                        { encoding: 'utf8', timeout: 15000 }
                    );
                    inspectionTarget = temporaryBinaryPath;
                } catch (compilationError) {
                    // Fall back to existing compiled artifact if available in project build folder
                    let fallbackResolved = false;
                    const projectRoot = findProjectRoot(sourceFilePath);
                    if (projectRoot) {
                        const packageName = readPackageName(projectRoot);
                        const candidatePaths = [
                            resolveArtifactPath(projectRoot, activeBuildProfile, packageName),
                            resolveArtifactPath(projectRoot, 'release', packageName),
                            resolveArtifactPath(projectRoot, 'debug', packageName),
                            path.join(projectRoot, 'build', '.cache', 'stage', activeBuildProfile, 'bin', `${packageName}.slxb`),
                            path.join(projectRoot, 'build', '.cache', 'stage', 'release', 'bin', `${packageName}.slxb`),
                            path.join(projectRoot, 'build', '.cache', 'stage', 'debug', 'bin', `${packageName}.slxb`),
                        ];
                        for (const candidatePath of candidatePaths) {
                            if (fs.existsSync(candidatePath)) {
                                inspectionTarget = candidatePath;
                                fallbackResolved = true;
                                break;
                            }
                        }
                    }
                    if (!fallbackResolved) {
                        return `// Compilation Failed for inspection of ${sourceFilePath}:\n// ${String(compilationError)}`;
                    }
                }
            }

            const { stdout: executionOutput } = await execFileAsync(
                this.solixBinaryPath,
                ['info', this.commandFlag, inspectionTarget],
                { encoding: 'utf8', timeout: 15000 }
            );
            return executionOutput;
        } catch (executionError) {
            return `// Failed to inspect ${this.commandFlag} for ${sourceFilePath}:\n// ${String(executionError)}`;
        } finally {
            if (temporaryDirectory && fs.existsSync(temporaryDirectory)) {
                try {
                    fs.rmSync(temporaryDirectory, { recursive: true, force: true });
                } catch {
                    // Suppress temporary cleanup failure
                }
            }
        }
    }

    public refresh(targetUri: vscode.Uri): void {
        this.onDidChangeEmitter.fire(targetUri);
    }
}

/**
 * Registers all client-side Solix commands, virtual document providers, and CodeLens actions.
 */
export function registerSolixCommands(
    extensionContext: vscode.ExtensionContext,
    languageClient: LanguageClient,
    solixBinaryPath: string
): void {
    let activeTerminal: vscode.Terminal | undefined;

    const getOrCreateTerminal = (terminalName: string): vscode.Terminal => {
        if (!activeTerminal || activeTerminal.exitStatus !== undefined) {
            activeTerminal = vscode.window.createTerminal(terminalName);
        }
        return activeTerminal;
    };

    // 1. solix.runMain
    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.runMain', async (documentArgument?: string | vscode.Uri) => {
            await vscode.workspace.saveAll(false);
            const targetUri = resolveTargetUri(documentArgument);
            const terminal = getOrCreateTerminal('Solix Run');
            terminal.show();

            const shellKind = detectTerminalShellKind();
            if (targetUri && targetUri.fsPath) {
                const targetFilePath = targetUri.fsPath;
                const projectRoot = findProjectRoot(targetFilePath);
                if (projectRoot) {
                    const packageName = readPackageName(projectRoot);
                    const artifactPath = resolveArtifactPath(projectRoot, activeBuildProfile, packageName);
                    const buildArgs = buildProfileCommandArgs('build', activeBuildProfile).join(' ');
                    const runArgs = buildProfileCommandArgs('run', activeBuildProfile, `"${artifactPath}"`).join(' ');
                    terminal.sendText(
                        formatShellChainedCommands(
                            [
                                { executable: solixBinaryPath, args: buildArgs },
                                { executable: solixBinaryPath, args: runArgs },
                            ],
                            shellKind,
                            projectRoot
                        )
                    );
                } else {
                    const runArgs = buildProfileCommandArgs('run', activeBuildProfile, `"${targetFilePath}"`).join(' ');
                    terminal.sendText(
                        formatShellChainedCommands([{ executable: solixBinaryPath, args: runArgs }], shellKind)
                    );
                }
            } else {
                const runArgs = buildProfileCommandArgs('run', activeBuildProfile).join(' ');
                terminal.sendText(
                    formatShellChainedCommands([{ executable: solixBinaryPath, args: runArgs }], shellKind)
                );
            }
        })
    );

    // 1b. solix.debugMain
    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.debugMain', async (documentArgument?: string | vscode.Uri) => {
            await vscode.workspace.saveAll(false);
            const targetUri = resolveTargetUri(documentArgument);
            const targetPath = targetUri?.fsPath || vscode.window.activeTextEditor?.document.uri.fsPath;
            await vscode.debug.startDebugging(undefined, {
                type: 'solix',
                name: 'Debug Solix Main',
                request: 'launch',
                program: targetPath,
                profile: activeBuildProfile,
                stopOnEntry: false,
                testMode: false
            });
        })
    );

    // 2. solix.runTest
    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.runTest', async (documentArgument?: string | vscode.Uri) => {
            await vscode.workspace.saveAll(false);
            const targetUri = resolveTargetUri(documentArgument);
            const terminal = getOrCreateTerminal('Solix Test');
            terminal.show();

            const shellKind = detectTerminalShellKind();
            const testProfile = 'test';
            if (targetUri && targetUri.fsPath) {
                const targetFilePath = targetUri.fsPath;
                const projectRoot = findProjectRoot(targetFilePath);
                if (projectRoot) {
                    const testArgs = buildProfileCommandArgs('test', testProfile).join(' ');
                    terminal.sendText(
                        formatShellChainedCommands(
                            [{ executable: solixBinaryPath, args: testArgs }],
                            shellKind,
                            projectRoot
                        )
                    );
                } else {
                    const testArgs = buildProfileCommandArgs('test', testProfile, `"${targetFilePath}"`).join(' ');
                    terminal.sendText(
                        formatShellChainedCommands([{ executable: solixBinaryPath, args: testArgs }], shellKind)
                    );
                }
            } else {
                const testArgs = buildProfileCommandArgs('test', testProfile).join(' ');
                terminal.sendText(
                    formatShellChainedCommands([{ executable: solixBinaryPath, args: testArgs }], shellKind)
                );
            }
        })
    );

    // 2b. solix.debugTest
    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.debugTest', async (documentArgument?: string | vscode.Uri) => {
            await vscode.workspace.saveAll(false);
            const targetUri = resolveTargetUri(documentArgument);
            const targetPath = targetUri?.fsPath || vscode.window.activeTextEditor?.document.uri.fsPath;
            await vscode.debug.startDebugging(undefined, {
                type: 'solix',
                name: 'Debug Solix Test',
                request: 'launch',
                program: targetPath,
                profile: 'test',
                stopOnEntry: false,
                testMode: true
            });
        })
    );

    // 3. solix.buildProject
    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.buildProject', async () => {
            await vscode.workspace.saveAll(false);
            const terminal = getOrCreateTerminal('Solix Build');
            terminal.show();

            const shellKind = detectTerminalShellKind();
            const buildArgs = buildProfileCommandArgs('build', activeBuildProfile).join(' ');
            const activeUri = vscode.window.activeTextEditor?.document.uri;
            if (activeUri && activeUri.fsPath) {
                const projectRoot = findProjectRoot(activeUri.fsPath);
                if (projectRoot) {
                    terminal.sendText(
                        formatShellChainedCommands(
                            [{ executable: solixBinaryPath, args: buildArgs }],
                            shellKind,
                            projectRoot
                        )
                    );
                    return;
                }
            }
            terminal.sendText(
                formatShellChainedCommands([{ executable: solixBinaryPath, args: buildArgs }], shellKind)
            );
        })
    );

    // 4. solix.syncPackages
    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.syncPackages', async () => {
            await vscode.workspace.saveAll(false);
            const terminal = getOrCreateTerminal('Solix Sync');
            terminal.show();

            const shellKind = detectTerminalShellKind();
            const buildArgs = buildProfileCommandArgs('build', activeBuildProfile).join(' ');
            const activeUri = vscode.window.activeTextEditor?.document.uri;
            if (activeUri && activeUri.fsPath) {
                const projectRoot = findProjectRoot(activeUri.fsPath);
                if (projectRoot) {
                    terminal.sendText(
                        formatShellChainedCommands(
                            [{ executable: solixBinaryPath, args: buildArgs }],
                            shellKind,
                            projectRoot
                        )
                    );
                    return;
                }
            }
            terminal.sendText(
                formatShellChainedCommands([{ executable: solixBinaryPath, args: buildArgs }], shellKind)
            );
        })
    );

    // 5. solix.selectProfile
    profileStatusBarItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 99);
    profileStatusBarItem.command = 'solix.selectProfile';
    profileStatusBarItem.text = `$(tools) Solix: ${activeBuildProfile}`;
    profileStatusBarItem.tooltip = 'Click to switch active Solix build profile';
    profileStatusBarItem.show();
    extensionContext.subscriptions.push(profileStatusBarItem);

    // 5b. Build Button in Status Bar
    const buildStatusBarItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 100);
    buildStatusBarItem.command = 'solix.buildProject';
    buildStatusBarItem.text = '$(gear) Build';
    buildStatusBarItem.tooltip = `Build Solix Project (solix build --profile ${activeBuildProfile})`;
    buildStatusBarItem.show();
    extensionContext.subscriptions.push(buildStatusBarItem);

    const refreshProfileWatcher = vscode.workspace.createFileSystemWatcher('**/manifest.{yaml,yml,toml}');
    const syncSelectedProfileFromManifest = () => {
        const availableProfiles = loadActiveProjectProfiles();
        if (
            availableProfiles.length > 0 &&
            !availableProfiles.some((entry) => entry.label === activeBuildProfile)
        ) {
            activeBuildProfile = availableProfiles[0].label;
            if (profileStatusBarItem) {
                profileStatusBarItem.text = `$(tools) Solix: ${activeBuildProfile}`;
            }
            buildStatusBarItem.tooltip = `Build Solix Project (solix build --profile ${activeBuildProfile})`;
        }
    };
    if (typeof refreshProfileWatcher.onDidChange === 'function') {
        refreshProfileWatcher.onDidChange(syncSelectedProfileFromManifest);
    }
    if (typeof refreshProfileWatcher.onDidCreate === 'function') {
        refreshProfileWatcher.onDidCreate(syncSelectedProfileFromManifest);
    }
    extensionContext.subscriptions.push(refreshProfileWatcher);

    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.selectProfile', async () => {
            const manifestProfiles = loadActiveProjectProfiles();
            const profileSelection = await vscode.window.showQuickPick(
                manifestProfiles,
                { placeHolder: 'Select active Solix build profile' }
            );

            if (profileSelection) {
                activeBuildProfile = profileSelection.label;
                if (profileStatusBarItem) {
                    profileStatusBarItem.text = `$(tools) Solix: ${activeBuildProfile}`;
                }
                buildStatusBarItem.tooltip = `Build Solix Project (solix build --profile ${activeBuildProfile})`;
                vscode.window.showInformationMessage(`Active Solix build profile set to: ${activeBuildProfile}`);
            }
        })
    );

    // 6. Virtual Provider: Disassembly (solix-disasm://)
    const disasmProvider = new VirtualContentProvider('--disasm', solixBinaryPath);
    extensionContext.subscriptions.push(
        vscode.workspace.registerTextDocumentContentProvider('solix-disasm', disasmProvider)
    );

    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.showDisassembly', async () => {
            const activeEditor = vscode.window.activeTextEditor;
            if (!activeEditor) {
                vscode.window.showInformationMessage('No active Solix document to disassemble.');
                return;
            }

            const activeUri = activeEditor.document.uri;
            const virtualUri = vscode.Uri.parse(`solix-disasm:${activeUri.fsPath}.slxdasm`);
            disasmProvider.refresh(virtualUri);

            const virtualDocument = await vscode.workspace.openTextDocument(virtualUri);
            await vscode.window.showTextDocument(virtualDocument, {
                viewColumn: vscode.ViewColumn.Beside,
                preserveFocus: true,
            });
        })
    );

    // 7. Virtual Provider: Synthesized API Header (solix-api://)
    const apiProvider = new VirtualContentProvider('--api', solixBinaryPath, languageClient);
    extensionContext.subscriptions.push(
        vscode.workspace.registerTextDocumentContentProvider('solix-api', apiProvider)
    );

    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.showSynthesizedApi', async () => {
            const activeEditor = vscode.window.activeTextEditor;
            if (!activeEditor) {
                vscode.window.showInformationMessage('No active Solix document to inspect API.');
                return;
            }

            const activeUri = activeEditor.document.uri;
            const virtualUri = vscode.Uri.parse(`solix-api:${activeUri.fsPath}.api.slx`);
            apiProvider.refresh(virtualUri);

            const virtualDocument = await vscode.workspace.openTextDocument(virtualUri);
            await vscode.window.showTextDocument(virtualDocument, {
                viewColumn: vscode.ViewColumn.Beside,
                preserveFocus: true,
            });
        })
    );

    // 8. solix.restartServer
    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.restartServer', async () => {
            vscode.window.showInformationMessage('Restarting Solix Language Server...');
            try {
                if (languageClient.isRunning()) {
                    await languageClient.restart();
                } else {
                    await languageClient.start();
                }
                vscode.window.showInformationMessage('Solix Language Server restarted.');
            } catch (restartError) {
                vscode.window.showErrorMessage(`Failed to restart server: ${String(restartError)}`);
            }
        })
    );

    // 9. solix.showReferences (BUG-06)
    extensionContext.subscriptions.push(
        vscode.commands.registerCommand('solix.showReferences', async (uriStr?: string, position?: { line: number; character: number }) => {
            const activeEditor = vscode.window.activeTextEditor;
            const targetUri = uriStr ? vscode.Uri.parse(uriStr) : activeEditor?.document.uri;
            if (!targetUri) {
                return;
            }

            const targetPosition = position
                ? new vscode.Position(position.line, position.character)
                : activeEditor?.selection.active;
            if (!targetPosition) {
                return;
            }

            const locations = await vscode.commands.executeCommand<vscode.Location[]>(
                'vscode.executeReferenceProvider',
                targetUri,
                targetPosition
            );

            await vscode.commands.executeCommand(
                'editor.action.showReferences',
                targetUri,
                targetPosition,
                locations ?? []
            );
        })
    );
}
