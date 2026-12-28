if (args.Length == 1 && args[0] == "--session") {
    using var session = new Canto.Session();
    while (System.Console.ReadLine() is string command)
        System.Console.WriteLine(session.Send(command));
} else {
    System.Console.WriteLine(Canto.Request(System.Console.In.ReadToEnd()));
}
