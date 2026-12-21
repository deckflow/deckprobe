// Run by Node in the deadline test. A bounded delay also prevents an orphan
// from running indefinitely if the server's cancellation logic regresses.
setTimeout(() => process.exit(0), 10000);
