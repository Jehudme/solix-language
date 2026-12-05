import * as vscode from 'vscode';

/**
 * Task provider exposing standard Solix build and execution workflows.
 */
export class SolixTaskProvider implements vscode.TaskProvider {
    static readonly taskType = 'solix';

    constructor(private readonly solixBinaryPath: string) {}

    public provideTasks(): vscode.Task[] {
        return this.createTasks();
    }

    public resolveTask(task: vscode.Task): vscode.Task | undefined {
        const taskDefinition = task.definition;
        if (taskDefinition.type === SolixTaskProvider.taskType) {
            const extraArgs: string[] = Array.isArray(taskDefinition.args)
                ? [...taskDefinition.args]
                : [];
            if (typeof taskDefinition.profile === 'string' && taskDefinition.profile.trim().length > 0) {
                extraArgs.push('--profile', taskDefinition.profile.trim());
            }
            return this.buildTask(
                taskDefinition.command || 'build',
                extraArgs,
                task.scope || vscode.TaskScope.Workspace
            );
        }
        return undefined;
    }

    private createTasks(): vscode.Task[] {
        const workspaceFolders = vscode.workspace.workspaceFolders;
        if (!workspaceFolders || workspaceFolders.length === 0) {
            return [];
        }

        const taskList: vscode.Task[] = [];

        for (const folder of workspaceFolders) {
            const buildDebugTask = this.buildTask('build', ['--debug'], folder);
            buildDebugTask.group = vscode.TaskGroup.Build;
            taskList.push(buildDebugTask);

            const buildReleaseTask = this.buildTask('build', ['--release'], folder);
            buildReleaseTask.group = vscode.TaskGroup.Build;
            taskList.push(buildReleaseTask);

            const buildTestTask = this.buildTask('build', ['--test'], folder);
            buildTestTask.group = vscode.TaskGroup.Test;
            taskList.push(buildTestTask);

            const runTask = this.buildTask('run', [], folder);
            taskList.push(runTask);
        }

        return taskList;
    }

    private buildTask(
        subcommand: string,
        extraArguments: string[],
        scope: vscode.WorkspaceFolder | vscode.TaskScope
    ): vscode.Task {
        const allArguments = [subcommand, ...extraArguments];
        const executionOptions: vscode.ProcessExecutionOptions = {};
        if (typeof scope === 'object' && 'uri' in scope) {
            executionOptions.cwd = scope.uri.fsPath;
        }
        const execution = new vscode.ProcessExecution(this.solixBinaryPath, allArguments, executionOptions);

        const taskName = `solix ${allArguments.join(' ')}`;
        return new vscode.Task(
            { type: SolixTaskProvider.taskType, command: subcommand, args: extraArguments },
            scope,
            taskName,
            'solix',
            execution,
            ['$solix']
        );
    }
}
