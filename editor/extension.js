const { execFile } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const vscode = require("vscode");

const keywords = [
  "async", "await", "fn", "if", "else", "while", "return", "let", "print",
  "import", "mod", "pub", "as",
];

const types = [
  "int", "bool", "string", "task", "vec", "struct", "Json", "Map", "Set",
  "HttpRequest", "HttpResponse", "HttpRouter", "HttpServer",
];

const builtins = [
  ["spawn", "spawn(task)", "Schedule a task on the cooperative runtime."],
  ["run", "run(task)", "Run a task and return its result."],
  ["sleep", "sleep(milliseconds)", "Create a task that completes after a delay."],
  ["len", "len(value)", "Return the length of a string, array, or vector."],
  ["substring", "substring(text, start, length)", "Copy a range from a string."],
  ["push", "push(vector, value)", "Append a value to a vector."],
  ["pop", "pop(vector)", "Remove and return the final vector value."],
  ["log", "log(level, message)", "Write a message to the Axle runtime log."],
  ["time_monotonic_ms", "time_monotonic_ms()", "Read monotonic time in milliseconds."],
  ["time_unix_ms", "time_unix_ms()", "Read Unix time in milliseconds."],
  ["time_sleep_ms", "time_sleep_ms(milliseconds)", "Sleep for a number of milliseconds."],
  ["json_parse", "json_parse(text)", "Parse a JSON string."],
  ["json_serialize", "json_serialize(value)", "Serialize a JSON value."],
  ["json_object", "json_object()", "Create a JSON object."],
  ["json_array", "json_array()", "Create a JSON array."],
  ["json_string", "json_string(value)", "Create a JSON string value."],
  ["json_number", "json_number(value)", "Create a JSON number value."],
  ["json_bool", "json_bool(value)", "Create a JSON boolean value."],
  ["json_object_set", "json_object_set(object, key, value)", "Set a JSON object property."],
  ["json_object_get", "json_object_get(object, key)", "Read a JSON object property."],
  ["json_array_append", "json_array_append(array, value)", "Append to a JSON array."],
  ["json_array_get", "json_array_get(array, index)", "Read a JSON array element."],
  ["map_new", "map_new()", "Create a string-keyed map."],
  ["map_set", "map_set(map, key, value)", "Set a map entry."],
  ["map_get", "map_get(map, key)", "Read a map entry."],
  ["map_remove", "map_remove(map, key)", "Remove a map entry."],
  ["map_size", "map_size(map)", "Return the number of map entries."],
  ["set_new", "set_new()", "Create a set."],
  ["set_add", "set_add(set, value)", "Add a value to a set."],
  ["set_contains", "set_contains(set, value)", "Check whether a set contains a value."],
  ["set_remove", "set_remove(set, value)", "Remove a value from a set."],
  ["set_size", "set_size(set)", "Return the number of set values."],
  ["http_router_new", "http_router_new()", "Create an HTTP router."],
  ["http_router_add", "http_router_add(router, method, path, handler)", "Register an HTTP route."],
  ["http_serve", "http_serve(router, address, port)", "Serve requests with an HTTP router."],
  ["http_request_method", "http_request_method(request)", "Read the HTTP request method."],
  ["http_request_path", "http_request_path(request)", "Read the HTTP request path."],
  ["http_request_body", "http_request_body(request)", "Read the HTTP request body."],
  ["http_request_header", "http_request_header(request, name)", "Read an HTTP request header."],
  ["http_response_status", "http_response_status(response, status)", "Set the HTTP response status."],
  ["http_response_body", "http_response_body(response, body)", "Set the HTTP response body."],
  ["http_response_header", "http_response_header(response, name, value)", "Set an HTTP response header."],
];

const snippets = [
  ["main", "fn main() -> int {\n\t$0\n}", "Create an Axle entry point."],
  ["fn definition", "fn ${1:name}(${2}) -> ${3:int} {\n\t$0\n}", "Create a typed function."],
  ["if block", "if (${1:condition}) {\n\t$0\n}", "Create an if block."],
  ["if/else block", "if (${1:condition}) {\n\t$2\n} else {\n\t$0\n}", "Create an if/else block."],
  ["while loop", "while (${1:condition}) {\n\t$0\n}", "Create a while loop."],
  ["print statement", "print(${1:value});", "Print a value."],
];

function makeCompletionItems() {
  const result = [];
  for (const keyword of keywords) {
    const item = new vscode.CompletionItem(keyword, vscode.CompletionItemKind.Keyword);
    item.detail = "Axle keyword";
    result.push(item);
  }
  for (const type of types) {
    const item = new vscode.CompletionItem(type, vscode.CompletionItemKind.Class);
    item.detail = "Axle type";
    result.push(item);
  }
  for (const [label, signature, description] of builtins) {
    const item = new vscode.CompletionItem(label, vscode.CompletionItemKind.Function);
    item.detail = signature;
    item.documentation = new vscode.MarkdownString(description);
    result.push(item);
  }
  for (const [label, body, description] of snippets) {
    const item = new vscode.CompletionItem(label, vscode.CompletionItemKind.Snippet);
    item.insertText = new vscode.SnippetString(body);
    item.detail = description;
    result.push(item);
  }
  return result;
}

function runCompiler(executable, args, cwd) {
  return new Promise((resolve, reject) => {
    execFile(executable, args, { cwd }, (error, stdout, stderr) => {
      if (error) {
        const detail = (stderr || stdout || error.message).trim();
        reject(new Error(detail));
        return;
      }
      resolve(stdout);
    });
  });
}

async function debugCurrentFile() {
  const editor = vscode.window.activeTextEditor;
  if (!editor || editor.document.languageId !== "axle") {
    throw new Error("Open an Axle (.axl) file before starting the debugger.");
  }
  if (editor.document.isDirty && !(await editor.document.save())) {
    throw new Error("Save the Axle file before starting the debugger.");
  }

  const sourcePath = editor.document.uri.fsPath;
  const workspace = vscode.workspace.getWorkspaceFolder(editor.document.uri);
  const cwd = workspace ? workspace.uri.fsPath : path.dirname(sourcePath);
  const configuration = vscode.workspace.getConfiguration("axle");
  const compilerPath = configuration.get("compilerPath", "axle");
  const debuggerPath = configuration.get("debuggerPath", "gdb");
  const sourceId = crypto.createHash("sha1").update(sourcePath).digest("hex").slice(0, 12);
  const outputDirectory = path.join(os.tmpdir(), "axle-vscode-debug");
  const executablePath = path.join(
    outputDirectory,
    `${path.basename(sourcePath, path.extname(sourcePath))}-${sourceId}`,
  );

  await fs.mkdir(outputDirectory, { recursive: true });
  await runCompiler(compilerPath, ["debug-build", sourcePath, "-o", executablePath], cwd);

  const started = await vscode.debug.startDebugging(workspace, {
    name: `Axle: ${path.basename(sourcePath)}`,
    type: "cppdbg",
    request: "launch",
    program: executablePath,
    cwd,
    args: [],
    stopAtEntry: false,
    externalConsole: false,
    MIMode: "gdb",
    miDebuggerPath: debuggerPath,
  });
  if (!started) {
    throw new Error("The C/C++ debug adapter could not start.");
  }
}

function activate(context) {
  context.subscriptions.push(
    vscode.languages.registerCompletionItemProvider(
      { language: "axle" },
      { provideCompletionItems: () => makeCompletionItems() },
      ..."abcdefghijklmnopqrstuvwxyz_".split(""),
    ),
  );
  context.subscriptions.push(
    vscode.commands.registerCommand("axle.debugCurrentFile", async () => {
      try {
        await debugCurrentFile();
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        await vscode.window.showErrorMessage(`Axle debug failed: ${message}`);
      }
    }),
  );
}

function deactivate() {}

module.exports = { activate, deactivate };
