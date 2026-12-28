// mac-window windows <pid>   prints how many windows of that process are on screen
// mac-window quit <pid>      asks the app to quit, as the Dock's menu does
import AppKit

let arguments = CommandLine.arguments
let pid = pid_t(arguments[2])!
if arguments[1] == "quit" {
    exit(NSRunningApplication(processIdentifier: pid)?.terminate() == true ? 0 : 1)
}
let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
let mine = all.filter { ($0[kCGWindowOwnerPID as String] as? pid_t) == pid && ($0[kCGWindowLayer as String] as? Int) == 0 }
print(mine.count)
