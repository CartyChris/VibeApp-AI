Runs that survive being interrupted, and results that say how sure they are. Nothing is removed, and models, chats, settings and training data open as before.

- **Stopped runs carry on.** Stop, crash or quit halfway, and the next run keeps the finished steps and makes only the rest. Repeating a three-step run took 0.2 seconds instead of 67.
- **Fine-tunes continue** from their last checkpoint.
- **Works on every Apple silicon Mac.** The engines in 1.6.1 needed an M4 for quantized GGUF models. They are rebuilt from the same source for M1 and later, with every model family kept.
- **Results show a margin of error,** and the app says when two sizes are too close to call.
- **Incomplete downloads are caught** when you attach them, and failed steps can be retried on their own with the reason in plain words.
- **If the GPU can't run a model,** measurements move to the processor. The Mac stays awake while a task runs.
- **Fixed:** half-finished files being reused, code checks with Homebrew's Python, and screens cut off in smaller windows.

[Full list of changes](https://github.com/CartyChris/Quantize-AI/blob/v1.7.0/CHANGELOG.md)

SHA-256 of Quantize-AI-1.7.0.dmg: `5460a80fc2c0eaa0ec436da2251d82a53b433a1ab0fb31d1f0fa64156fbc9341`

macOS 14 or later on Apple silicon. The app is not notarized, so the first launch needs right-click, then Open.
