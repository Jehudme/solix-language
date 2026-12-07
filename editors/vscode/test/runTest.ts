import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { runTests } from '@vscode/test-electron';

function resolveSolixBinary(extensionDevelopmentPath: string): string {
    if (process.env.SOLIX_BIN && fs.existsSync(process.env.SOLIX_BIN)) {
        return path.resolve(process.env.SOLIX_BIN);
    }

    const exeName = process.platform === 'win32' ? 'solix.exe' : 'solix';
    const repoRoot = path.resolve(extensionDevelopmentPath, '../..');
    const candidates = [
        path.join(repoRoot, 'target', 'debug', exeName),
        path.join(repoRoot, 'target', 'release', exeName),
        path.join(os.homedir(), '.cargo', 'bin', exeName),
        path.join(os.homedir(), '.local', 'bin', exeName),
    ];

    for (const candidate of candidates) {
        if (fs.existsSync(candidate)) {
            return candidate;
        }
    }

    return exeName;
}

function createSampleWorkspace(solixBinaryPath: string): string {
    const workspaceDir = fs.mkdtempSync(path.join(os.tmpdir(), 'solix-vscode-e2e-'));
    fs.mkdirSync(path.join(workspaceDir, 'src'), { recursive: true });
    fs.mkdirSync(path.join(workspaceDir, 'tests'), { recursive: true });
    fs.mkdirSync(path.join(workspaceDir, '.vscode'), { recursive: true });

    fs.writeFileSync(
        path.join(workspaceDir, 'manifest.yaml'),
        [
            'configuration:',
            '  name: e2e_sample',
            '  version: "1.0.0"',
            '  description: "Headless VS Code E2E test project"',
            '  license: "MIT"',
            '  authors: []',
            '',
            'profiles:',
            '  debug:',
            '    entrypoint: Main::main',
            '    optimization_level: 0',
            '    inline_threshold: 8',
            '    debug_symbols: true',
            '    static: false',
            '    sources:',
            '      - src',
            '    platforms:',
            '      - host',
            '  release:',
            '    entrypoint: Main::main',
            '    optimization_level: 3',
            '    inline_threshold: 16',
            '    debug_symbols: false',
            '    static: true',
            '    sources:',
            '      - src',
            '    platforms:',
            '      - all',
            '  test:',
            '    entrypoint: TestRunner::test',
            '    optimization_level: 0',
            '    inline_threshold: 8',
            '    debug_symbols: true',
            '    static: false',
            '    sources:',
            '      - src',
            '      - tests',
            '    platforms:',
            '      - host',
            '',
        ].join('\n'),
        'utf8'
    );

    fs.writeFileSync(
        path.join(workspaceDir, 'src', 'helper.slx'),
        [
            'public class Helper {',
            '    public int32 value;',
            '',
            '    public Helper(int32 initial_value) {',
            '        this.value = initial_value;',
            '    }',
            '',
            '    public int32 get_value() {',
            '        return this.value;',
            '    }',
            '',
            '    public static int32 compute(int32 input_val) {',
            '        return input_val * 2;',
            '    }',
            '}',
            '',
        ].join('\n'),
        'utf8'
    );

    fs.writeFileSync(
        path.join(workspaceDir, 'src', 'main.slx'),
        [
            'public class Main {',
            '    public static int32 main() {',
            '        Helper helper = new Helper(21);',
            '        int32 doubled = Helper::compute(helper.get_value());',
            '        return doubled;',
            '    }',
            '}',
            '',
        ].join('\n'),
        'utf8'
    );

    fs.writeFileSync(
        path.join(workspaceDir, 'tests', 'test_runner.slx'),
        [
            'public class TestRunner {',
            '    public static int32 test() {',
            '        return Helper::compute(10);',
            '    }',
            '}',
            '',
        ].join('\n'),
        'utf8'
    );

    fs.writeFileSync(
        path.join(workspaceDir, '.vscode', 'settings.json'),
        JSON.stringify(
            {
                'solix.lsp.path': solixBinaryPath,
                'solix.toolchain.path': solixBinaryPath,
            },
            null,
            2
        ),
        'utf8'
    );

    return workspaceDir;
}

async function main(): Promise<void> {
    // Compiled into build/out/test/runTest.js -> extension root is 3 levels up
    const extensionDevelopmentPath = path.resolve(__dirname, '../../../');
    const extensionTestsPath = path.resolve(__dirname, './suite/index');
    const solixBinaryPath = resolveSolixBinary(extensionDevelopmentPath);
    const workspaceDir = createSampleWorkspace(solixBinaryPath);

    try {
        console.log(`Using Solix binary: ${solixBinaryPath}`);
        console.log(`Opening E2E workspace: ${workspaceDir}`);

        await runTests({
            extensionDevelopmentPath,
            extensionTestsPath,
            extensionTestsEnv: {
                SOLIX_E2E_WORKSPACE: workspaceDir,
                SOLIX_BIN: solixBinaryPath,
            },
            launchArgs: [workspaceDir, '--disable-gpu', '--disable-updates', '--no-sandbox'],
        });
    } catch (error) {
        console.error('Failed to run VS Code extension host tests:', error);
        process.exit(1);
    } finally {
        try {
            fs.rmSync(workspaceDir, { recursive: true, force: true });
        } catch {
            // Best-effort temp cleanup
        }
    }
}

main();
