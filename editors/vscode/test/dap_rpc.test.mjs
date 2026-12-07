/**
 * Headless Node.js DAP integration test for Solix Debug Adapter.
 *
 * Verifies that `solix dap --stdio` handles full DAP sessions:
 * initialize -> launch -> setBreakpoints -> configurationDone -> hit breakpoint ->
 * stackTrace -> scopes -> variables -> expand fields -> step -> evaluate -> continue -> terminated/exited.
 * Tests both direct .slx source execution and compiled .slxarc archive container execution.
 */

import * as childProcess from 'child_process';
import * as path from 'path';
import * as fs from 'fs';
import * as assert from 'assert';
import { fileURLToPath } from 'url';

const currentDir = path.dirname(fileURLToPath(import.meta.url));

function locateSolixBinary() {
    if (process.env.SOLIX_BIN && fs.existsSync(process.env.SOLIX_BIN)) {
        return process.env.SOLIX_BIN;
    }
    const exeSuffix = process.platform === 'win32' ? '.exe' : '';
    const candidates = [
        path.resolve(currentDir, `../../../target/debug/solix${exeSuffix}`),
        path.resolve(currentDir, `../../../target/release/solix${exeSuffix}`),
    ];

    for (const candidate of candidates) {
        if (fs.existsSync(candidate)) {
            return candidate;
        }
    }

    throw new Error('Could not find compiled solix binary in target directory');
}

class DapClient {
    constructor(processRef) {
        this.process = processRef;
        this.sequenceNumber = 1;
        this.pendingRequests = new Map();
        this.eventListeners = [];
        this.collectedOutputMessages = [];
        this.buffer = '';

        this.process.stdout.on('data', (chunk) => {
            this.buffer += chunk.toString('utf8');
            this.processBuffer();
        });
    }

    processBuffer() {
        while (true) {
            const headerEndIndex = this.buffer.indexOf('\r\n\r\n');
            if (headerEndIndex === -1) {
                break;
            }

            const headerText = this.buffer.slice(0, headerEndIndex);
            const contentLengthMatch = headerText.match(/Content-Length:\s*(\d+)/i);
            if (!contentLengthMatch) {
                break;
            }

            const contentLength = parseInt(contentLengthMatch[1], 10);
            const bodyStartIndex = headerEndIndex + 4;
            if (this.buffer.length < bodyStartIndex + contentLength) {
                break;
            }

            const messageBody = this.buffer.slice(bodyStartIndex, bodyStartIndex + contentLength);
            this.buffer = this.buffer.slice(bodyStartIndex + contentLength);

            try {
                const parsedMessage = JSON.parse(messageBody);
                this.handleMessage(parsedMessage);
            } catch (jsonError) {
                console.error('Failed to parse DAP JSON-RPC body:', jsonError, messageBody);
            }
        }
    }

    handleMessage(message) {
        if (message.type === 'response') {
            const pendingCallback = this.pendingRequests.get(message.request_seq);
            if (pendingCallback) {
                this.pendingRequests.delete(message.request_seq);
                pendingCallback(message);
            }
        } else if (message.type === 'event') {
            if (message.event === 'output' && message.body && message.body.output) {
                this.collectedOutputMessages.push(message.body.output);
            }
            for (const listener of this.eventListeners) {
                listener(message);
            }
        }
    }

    sendRequest(commandName, requestArguments) {
        const currentSeq = this.sequenceNumber;
        this.sequenceNumber += 1;

        const requestObject = {
            seq: currentSeq,
            type: 'request',
            command: commandName,
        };
        if (requestArguments !== undefined) {
            requestObject.arguments = requestArguments;
        }

        const payloadString = JSON.stringify(requestObject);
        const headerString = `Content-Length: ${Buffer.byteLength(payloadString, 'utf8')}\r\n\r\n`;

        return new Promise((resolve, reject) => {
            const timeoutTimer = setTimeout(() => {
                this.pendingRequests.delete(currentSeq);
                reject(new Error(`DAP Request '${commandName}' timed out after 10000ms`));
            }, 10000);

            this.pendingRequests.set(currentSeq, (responseMessage) => {
                clearTimeout(timeoutTimer);
                if (responseMessage.success) {
                    resolve(responseMessage.body);
                } else {
                    reject(new Error(responseMessage.message || `DAP request '${commandName}' failed`));
                }
            });

            this.process.stdin.write(headerString + payloadString);
        });
    }

    waitForEvent(eventName, timeoutMs = 30000) {
        return new Promise((resolve, reject) => {
            const timeoutTimer = setTimeout(() => {
                reject(new Error(`Timed out waiting for event '${eventName}' after ${timeoutMs}ms`));
            }, timeoutMs);

            const listener = (eventMessage) => {
                if (eventMessage.event === eventName) {
                    clearTimeout(timeoutTimer);
                    const listenerIndex = this.eventListeners.indexOf(listener);
                    if (listenerIndex >= 0) {
                        this.eventListeners.splice(listenerIndex, 1);
                    }
                    resolve(eventMessage.body);
                }
            };

            this.eventListeners.push(listener);
        });
    }
}

async function executeDapSession(targetProgramPath, mainSourcePath, workspaceRoot, testLabel) {
    console.log(`\n--- Running Session: ${testLabel} ---`);
    console.log(`Target Program: ${targetProgramPath}`);

    const solixBinary = locateSolixBinary();

    const dapProcess = childProcess.spawn(solixBinary, ['dap', '--stdio'], {
        stdio: ['pipe', 'pipe', 'inherit'],
        env: {
            ...process.env,
            RUST_BACKTRACE: '1'
        }
    });

    const dapClient = new DapClient(dapProcess);

    try {
        // 1. Initialize
        const initPromise = dapClient.sendRequest('initialize', {
            adapterID: 'solix',
            clientID: 'vscode-headless-test',
            linesStartAt1: true,
            columnsStartAt1: true,
            supportsVariableType: true
        });
        const initializedEventPromise = dapClient.waitForEvent('initialized');
        const capabilities = await initPromise;
        assert.ok(capabilities.supportsConfigurationDoneRequest);
        await initializedEventPromise;

        // 2. Launch
        await dapClient.sendRequest('launch', {
            program: targetProgramPath,
            cwd: workspaceRoot,
            stopOnEntry: false
        });

        // 3. SetBreakpoints on line 47 of main.slx
        const breakpointsResponse = await dapClient.sendRequest('setBreakpoints', {
            source: {
                path: mainSourcePath,
                name: 'main.slx'
            },
            breakpoints: [
                { line: 47 }
            ]
        });
        assert.ok(breakpointsResponse.breakpoints.length > 0);
        assert.strictEqual(breakpointsResponse.breakpoints[0].verified, true);
        assert.strictEqual(breakpointsResponse.breakpoints[0].line, 47);

        // 4. ConfigurationDone
        const stoppedEventPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('configurationDone');

        // 5. Stopped Event at Breakpoint
        const stoppedEventBody = await stoppedEventPromise;
        assert.strictEqual(stoppedEventBody.reason, 'breakpoint');

        // 6. StackTrace
        const stackTraceResponse = await dapClient.sendRequest('stackTrace', { threadId: 1 });
        assert.ok(stackTraceResponse.stackFrames.length >= 1);
        const topFrame = stackTraceResponse.stackFrames[0];
        assert.ok(topFrame.name === 'main' || topFrame.name.endsWith('::main'), 'Top frame must be main function');
        assert.strictEqual(topFrame.line, 47, 'Top frame must be on line 47');
        assert.ok(topFrame.source && topFrame.source.path, 'Top frame must have source path');
        assert.ok(topFrame.source.path.endsWith('main.slx'), 'Top frame path must point to main.slx');
        assert.ok(path.isAbsolute(topFrame.source.path), 'Top frame path must be canonical absolute path');

        // 7. Scopes
        const scopesResponse = await dapClient.sendRequest('scopes', { frameId: topFrame.id });
        assert.ok(scopesResponse.scopes.length >= 2);
        const localsScope = scopesResponse.scopes.find(scope => scope.name === 'Locals & Parameters');
        assert.ok(localsScope, 'Locals & Parameters scope must be present');
        assert.ok(localsScope.variablesReference > 0);

        // 8. Variables (Locals)
        const variablesResponse = await dapClient.sendRequest('variables', {
            variablesReference: localsScope.variablesReference
        });
        const originPoint = variablesResponse.variables.find(variable => variable.name === 'origin_point');
        assert.ok(originPoint, 'origin_point must be in locals');
        assert.match(originPoint.value, /^(?:[\w]+::)*Point@0x[0-9A-Fa-f]+/, 'origin_point value must format as [pkg::]Point@0x...');
        assert.strictEqual(originPoint.type, 'Point');
        assert.ok(originPoint.variablesReference > 0, 'origin_point must have child variablesReference');

        const calculatedDistance = variablesResponse.variables.find(variable => variable.name === 'calculated_distance');
        assert.ok(calculatedDistance, 'calculated_distance must be in locals');
        assert.strictEqual(calculatedDistance.value, '30');
        assert.strictEqual(calculatedDistance.type, 'int32');

        // 9. Inspect object fields of origin_point
        const fieldsResponse = await dapClient.sendRequest('variables', {
            variablesReference: originPoint.variablesReference
        });
        const coordX = fieldsResponse.variables.find(field => field.name === 'coordinate_x');
        const coordY = fieldsResponse.variables.find(field => field.name === 'coordinate_y');
        assert.ok(coordX, 'coordinate_x must be in origin_point fields');
        assert.ok(coordY, 'coordinate_y must be in origin_point fields');
        assert.strictEqual(coordX.value, '10');
        assert.strictEqual(coordY.value, '20');

        // 10. Step Over (Next) to line 47
        const stepOverStoppedPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('next', { threadId: 1 });
        const stepOverBody = await stepOverStoppedPromise;
        assert.strictEqual(stepOverBody.reason, 'step');

        const steppedStackTrace = await dapClient.sendRequest('stackTrace', { threadId: 1 });
        const steppedTopFrame = steppedStackTrace.stackFrames[0];
        assert.ok(steppedTopFrame.name === 'main' || steppedTopFrame.name.endsWith('::main'), 'Stepped top frame must be main function');
        assert.strictEqual(steppedTopFrame.line, 48, 'Stepped frame must be on line 48');

        // After step over, static_result should be 100
        const steppedScopes = await dapClient.sendRequest('scopes', { frameId: steppedTopFrame.id });
        const steppedLocalsScope = steppedScopes.scopes.find(scope => scope.name === 'Locals & Parameters');
        const steppedVariables = await dapClient.sendRequest('variables', {
            variablesReference: steppedLocalsScope.variablesReference
        });
        const staticResult = steppedVariables.variables.find(variable => variable.name === 'static_result');
        assert.ok(staticResult, 'static_result must be in locals after stepping line 47');
        assert.strictEqual(staticResult.value, '100');

        // 11. Evaluate Expression
        const evaluateResponse = await dapClient.sendRequest('evaluate', {
            expression: '15 + 25',
            frameId: steppedTopFrame.id
        });
        assert.strictEqual(evaluateResponse.result, '40');

        // 12. Continue to Completion
        const terminatedPromise = dapClient.waitForEvent('terminated');
        const exitedPromise = dapClient.waitForEvent('exited');
        await dapClient.sendRequest('continue', { threadId: 1 });

        await terminatedPromise;
        const exitedBody = await exitedPromise;
        assert.strictEqual(exitedBody.exitCode, 0);

        // 13. Verify Output Events
        const allOutputs = dapClient.collectedOutputMessages.join('');
        assert.ok(allOutputs.includes('Calculated distance from origin: 30'), 'Must capture distance println output');
        assert.ok(allOutputs.includes('Static addition result: 100'), 'Must capture static result println output');

        // 14. Disconnect cleanly
        await dapClient.sendRequest('disconnect', {});

        console.log(`[PASS] ${testLabel} completed with 100% strict assertions verified!`);
    } finally {
        dapProcess.kill();
    }
}

async function executeFullWireCoverageSession(sourceFilePath, workspaceRoot) {
    console.log('\n--- Running Session: Full 21-Command & Feature Wire Coverage (.slx) ---');
    const solixBinary = locateSolixBinary();
    const dapProcess = childProcess.spawn(solixBinary, ['dap', '--stdio'], {
        stdio: ['pipe', 'pipe', 'inherit'],
        env: { ...process.env, RUST_BACKTRACE: '1' }
    });
    const dapClient = new DapClient(dapProcess);

    try {
        const initPromise = dapClient.sendRequest('initialize', {
            adapterID: 'solix',
            clientID: 'vscode-headless-test',
            linesStartAt1: true,
            columnsStartAt1: true,
            supportsVariableType: true
        });
        const initializedPromise = dapClient.waitForEvent('initialized');
        const capabilities = await initPromise;
        assert.strictEqual(capabilities.supportsFunctionBreakpoints, true);
        assert.strictEqual(capabilities.supportsConditionalBreakpoints, true);
        assert.strictEqual(capabilities.supportsHitConditionalBreakpoints, true);
        assert.strictEqual(capabilities.supportsLogPoints, true);
        assert.strictEqual(capabilities.supportsSetVariable, true);
        assert.strictEqual(capabilities.supportsModulesRequest, true);
        assert.strictEqual(capabilities.supportsDisassembleRequest, true);
        assert.strictEqual(capabilities.supportsTerminateRequest, true);
        await initializedPromise;

        // Launch with stopOnEntry + testMode
        await dapClient.sendRequest('launch', {
            program: sourceFilePath,
            cwd: workspaceRoot,
            stopOnEntry: true,
            testMode: true
        });

        // Set exception breakpoints
        await dapClient.sendRequest('setExceptionBreakpoints', {
            filters: ['thrown', 'uncaught']
        });

        // Set function breakpoint on MathHelper::add
        const funcBpRes = await dapClient.sendRequest('setFunctionBreakpoints', {
            breakpoints: [{ name: 'MathHelper::add' }]
        });
        assert.strictEqual(funcBpRes.breakpoints.length, 1);
        assert.strictEqual(funcBpRes.breakpoints[0].verified, true);

        // Set line breakpoint on line 44 (origin_point.distance_from_origin())
        await dapClient.sendRequest('setBreakpoints', {
            source: { path: sourceFilePath, name: 'main.slx' },
            breakpoints: [{ line: 44 }]
        });

        // ConfigurationDone -> stopped on entry
        const entryStoppedPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('configurationDone');
        const entryStopped = await entryStoppedPromise;
        assert.strictEqual(entryStopped.reason, 'entry');

        // Threads, Modules, Disassemble
        const threadsRes = await dapClient.sendRequest('threads');
        assert.strictEqual(threadsRes.threads.length, 1);
        assert.strictEqual(threadsRes.threads[0].id, 1);
        assert.strictEqual(threadsRes.threads[0].name, 'Solix Main Thread');

        const modulesRes = await dapClient.sendRequest('modules', {});
        assert.ok(modulesRes.modules.length >= 1, 'Expected at least 1 loaded module');

        const disasmRes = await dapClient.sendRequest('disassemble', {
            memoryReference: '0x0',
            instructionCount: 50
        });
        assert.ok(disasmRes.instructions.length >= 1, 'Expected disassembled instructions');
        assert.ok(disasmRes.instructions[0].address.startsWith('0x'));

        // Pause + Continue -> stopped with reason 'pause'
        await dapClient.sendRequest('pause', { threadId: 1 });
        const pauseStoppedPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('continue', { threadId: 1 });
        const pauseStopped = await pauseStoppedPromise;
        assert.strictEqual(pauseStopped.reason, 'pause');

        // Continue -> hits line 44 breakpoint
        const bpStoppedPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('continue', { threadId: 1 });
        const bpStopped = await bpStoppedPromise;
        assert.strictEqual(bpStopped.reason, 'breakpoint');

        // StepIn into distance_from_origin
        const stepInPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('stepIn', { threadId: 1 });
        const stepInBody = await stepInPromise;
        assert.strictEqual(stepInBody.reason, 'step');

        const stepInStack = await dapClient.sendRequest('stackTrace', { threadId: 1 });
        assert.ok(stepInStack.stackFrames.length >= 2, 'StepIn must enter distance_from_origin');
        assert.ok(stepInStack.stackFrames[0].name.includes('distance_from_origin'));

        // StepOut back to main
        const stepOutPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('stepOut', { threadId: 1 });
        const stepOutBody = await stepOutPromise;
        assert.strictEqual(stepOutBody.reason, 'step');

        const stepOutStack = await dapClient.sendRequest('stackTrace', { threadId: 1 });
        assert.strictEqual(stepOutStack.stackFrames.length, 1);
        assert.ok(stepOutStack.stackFrames[0].name.endsWith('main'));

        // SetVariable on local variable calculated_distance
        const scopesRes = await dapClient.sendRequest('scopes', {
            frameId: stepOutStack.stackFrames[0].id
        });
        const localsScope = scopesRes.scopes.find((scope) => scope.name === 'Locals & Parameters');
        await dapClient.sendRequest('setVariable', {
            variablesReference: localsScope.variablesReference,
            name: 'calculated_distance',
            value: '999'
        });
        const evalMutated = await dapClient.sendRequest('evaluate', {
            expression: 'calculated_distance',
            frameId: stepOutStack.stackFrames[0].id
        });
        assert.strictEqual(evalMutated.result, '999');

        // Set logpoint on line 48 (does not stop, emits output)
        await dapClient.sendRequest('setBreakpoints', {
            source: { path: sourceFilePath, name: 'main.slx' },
            breakpoints: [{ line: 48, logMessage: 'wire_log={static_result}' }]
        });

        // Continue -> hits function breakpoint on MathHelper::add
        const fnStoppedPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('continue', { threadId: 1 });
        const fnStopped = await fnStoppedPromise;
        assert.strictEqual(fnStopped.reason, 'function');

        // Clear function breakpoint and continue to completion
        await dapClient.sendRequest('setFunctionBreakpoints', { breakpoints: [] });
        const terminatedPromise = dapClient.waitForEvent('terminated');
        const exitedPromise = dapClient.waitForEvent('exited');
        await dapClient.sendRequest('continue', { threadId: 1 });
        await terminatedPromise;
        await exitedPromise;

        const allOutputs = dapClient.collectedOutputMessages.join('');
        assert.ok(allOutputs.includes('wire_log=I32(100)'), `Expected logpoint output, got: ${allOutputs}`);
        await dapClient.sendRequest('disconnect', {});

        console.log('[PASS] Full 21-Command & Feature Wire Coverage (.slx) passed!');
    } finally {
        dapProcess.kill();
    }
}

async function executeConditionalHitAndTerminateSession(workspaceRoot) {
    console.log('\n--- Running Session: Conditional/Hit Breakpoints & Terminate (.slx) ---');
    const loopDir = path.join(workspaceRoot, 'loop_fixture');
    fs.mkdirSync(loopDir, { recursive: true });
    const loopSourcePath = path.join(loopDir, 'loop.slx');
    fs.writeFileSync(
        loopSourcePath,
        [
            'void main() {',
            '    int32 acc = 0;',
            '    for (int32 index = 0; index < 5; index = index + 1) {',
            '        acc = acc + index;',
            '        int32 snap = acc;',
            '    }',
            '}',
            ''
        ].join('\n'),
        'utf8'
    );

    const solixBinary = locateSolixBinary();
    const dapProcess = childProcess.spawn(solixBinary, ['dap', '--stdio'], {
        stdio: ['pipe', 'pipe', 'inherit'],
        env: { ...process.env, RUST_BACKTRACE: '1' }
    });
    const dapClient = new DapClient(dapProcess);

    try {
        const initPromise = dapClient.sendRequest('initialize', { adapterID: 'solix' });
        const initializedPromise = dapClient.waitForEvent('initialized');
        await initPromise;
        await initializedPromise;

        await dapClient.sendRequest('launch', {
            program: loopSourcePath,
            cwd: workspaceRoot,
            stopOnEntry: false
        });

        await dapClient.sendRequest('setBreakpoints', {
            source: { path: loopSourcePath, name: 'loop.slx' },
            breakpoints: [
                { line: 4, hitCondition: '== 2' },
                { line: 5, condition: 'index == 3' }
            ]
        });

        // First stop: hitCondition == 2 (index == 1)
        const firstStopPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('configurationDone');
        const firstStop = await firstStopPromise;
        assert.strictEqual(firstStop.reason, 'breakpoint');
        const evalFirst = await dapClient.sendRequest('evaluate', { expression: 'index', frameId: 0 });
        assert.strictEqual(evalFirst.result, '1');

        // Clear hitCondition, keep condition index == 3
        await dapClient.sendRequest('setBreakpoints', {
            source: { path: loopSourcePath, name: 'loop.slx' },
            breakpoints: [{ line: 5, condition: 'index == 3' }]
        });
        const secondStopPromise = dapClient.waitForEvent('stopped');
        await dapClient.sendRequest('continue', { threadId: 1 });
        const secondStop = await secondStopPromise;
        assert.strictEqual(secondStop.reason, 'breakpoint');
        const evalSecond = await dapClient.sendRequest('evaluate', { expression: 'index', frameId: 0 });
        assert.strictEqual(evalSecond.result, '3');

        // Terminate mid-session
        const terminatedPromise = dapClient.waitForEvent('terminated');
        const exitedPromise = dapClient.waitForEvent('exited');
        await dapClient.sendRequest('terminate', {});
        await terminatedPromise;
        const exitedBody = await exitedPromise;
        assert.strictEqual(exitedBody.exitCode, 0);

        console.log('[PASS] Conditional/Hit Breakpoints & Terminate (.slx) passed!');
    } finally {
        dapProcess.kill();
    }
}

async function runFullDapSuite() {
    console.log('=== Running Solix Headless Industrial DAP E2E Conformance Suite ===');

    const os = await import('os');
    const tempWorkspace = fs.mkdtempSync(path.join(os.tmpdir(), 'solix-dap-rpc-'));
    const srcDir = path.join(tempWorkspace, 'src');
    const buildDir = path.join(tempWorkspace, 'build', 'debug');
    fs.mkdirSync(srcDir, { recursive: true });
    fs.mkdirSync(buildDir, { recursive: true });

    const mainSourceContent = [
        'package dap_test_workspace;',
        '',
        'native void println(string msg);',
        '',
        '',
        '/// Represents a 2D coordinate point with reference-counted heap allocation.',
        'class Point {',
        '    public int32 coordinate_x;',
        '    public int32 coordinate_y;',
        '',
        '    public Point(int32 initial_x, int32 initial_y) {',
        '        this.coordinate_x = initial_x;',
        '        this.coordinate_y = initial_y;',
        '    }',
        '',
        '    /// Returns the Manhattan distance from origin.',
        '    public int32 distance_from_origin() {',
        '        return this.coordinate_x + this.coordinate_y;',
        '    }',
        '',
        '    /// Deterministic destructor invoked upon scope exit.',
        '    ~Point() {',
        '        // Resource cleanup upon destruction',
        '    }',
        '}',
        '',
        '/// Static mathematical utilities class.',
        'class MathHelper {',
        '    /// Computes the sum of two integers.',
        '    public static int32 add(int32 operand_first, int32 operand_second) {',
        '        return operand_first + operand_second;',
        '    }',
        '}',
        '',
        '/// Unit test recognized by the Run Test CodeLens button.',
        'void test_addition() {',
        '    int32 computed_sum = MathHelper::add(15, 25);',
        '    assert(computed_sum == 40, "Sum calculation mismatch");',
        '}',
        '',
        '/// Application entry point recognized by the Run Main CodeLens button.',
        'void main() {',
        '    Point origin_point = new Point(10, 20);',
        '    int32 calculated_distance = origin_point.distance_from_origin();',
        '    println("Calculated distance from origin: 30");',
        '',
        '    int32 static_result = MathHelper::add(50, 50);',
        '    println("Static addition result: 100");',
        '}',
        '',
    ].join('\n');

    const sourceFilePath = path.join(srcDir, 'main.slx');
    fs.writeFileSync(sourceFilePath, mainSourceContent, 'utf8');

    const solixBinary = locateSolixBinary();
    const compiledBinaryPath = path.join(buildDir, 'dap_test_workspace.slxb');
    const compileResult = childProcess.spawnSync(
        solixBinary,
        ['compile', sourceFilePath, '--profile', 'debug', '-o', compiledBinaryPath],
        { encoding: 'utf8' }
    );
    assert.strictEqual(
        compileResult.status,
        0,
        `solix compile for DAP fixture failed: ${compileResult.stderr}`
    );

    try {
        // Run Suite A: Direct .slx Single Source File Session
        await executeDapSession(
            sourceFilePath,
            sourceFilePath,
            tempWorkspace,
            'Direct Source File (.slx) DAP Session'
        );

        // Run Suite B: Precompiled Binary (.slxb) Session
        await executeDapSession(
            compiledBinaryPath,
            sourceFilePath,
            tempWorkspace,
            'Precompiled Binary (.slxb) DAP Session'
        );

        // Run Suite C: Full 21-Command & Feature Wire Coverage
        await executeFullWireCoverageSession(sourceFilePath, tempWorkspace);

        // Run Suite D: Conditional/Hit Breakpoints & Terminate
        await executeConditionalHitAndTerminateSession(tempWorkspace);

        // Run Suite E: Packaged Archive (.slxp) Session
        const manifestYaml = [
            'configuration:',
            '  name: dap_test_workspace',
            '  version: 0.1.0',
            'profiles:',
            '  debug:',
            '    kind: executable',
            '    entrypoint: dap_test_workspace::main',
            '  release:',
            '    kind: executable',
            '    entrypoint: dap_test_workspace::main',
            ''
        ].join('\n');
        fs.writeFileSync(path.join(tempWorkspace, 'manifest.yaml'), manifestYaml, 'utf8');
        const buildResult = childProcess.spawnSync(
            solixBinary,
            ['build', '--profile', 'debug'],
            { cwd: tempWorkspace, encoding: 'utf8' }
        );
        assert.strictEqual(
            buildResult.status,
            0,
            `solix build for .slxp DAP fixture failed: ${buildResult.stderr}`
        );
        const slxpPath = path.join(buildDir, 'dap_test_workspace.slxp');
        assert.ok(fs.existsSync(slxpPath), `Expected .slxp artifact at ${slxpPath}`);
        await executeDapSession(
            slxpPath,
            sourceFilePath,
            tempWorkspace,
            'Packaged Archive (.slxp) DAP Session'
        );
    } finally {
        fs.rmSync(tempWorkspace, { recursive: true, force: true });
    }

    console.log('\n=== ALL INDUSTRIAL DAP E2E CONFORMANCE TESTS PASSED CLEANLY! ===\n');
}

runFullDapSuite().catch((error) => {
    console.error('Industrial DAP E2E Suite Failed:', error);
    process.exit(1);
});
