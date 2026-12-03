class DefectsWidget {
  late String uninitializedTitle;
  bool mounted = true;

  Future<void> saveAsync() async {}

  void badUnawaited() {
    saveAsync();
  }

  Future<void> goodAwaited() async {
    await saveAsync();
  }

  Future<void> badContextAndSetState(dynamic context, Function setState) async {
    await saveAsync();
    context.pop();
    setState(() {});
  }

  Future<void> goodMountedGuard(dynamic context, Function setState) async {
    await saveAsync();
    if (!mounted) return;
    context.pop();
    setState(() {});
  }

  void badDynamicCall(dynamic payload) {
    payload.process();
  }
}
