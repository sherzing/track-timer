import 'package:flutter/material.dart';

import 'api/api.dart';
import 'screens/login_screen.dart';
import 'screens/riders_screen.dart';
import 'screens/rides_screen.dart';
import 'screens/settings_screen.dart';
import 'screens/tracks_screen.dart';
import 'widgets/common.dart';

ThemeData buildTheme() {
  final scheme = ColorScheme.fromSeed(
    seedColor: accent,
    brightness: Brightness.dark,
  ).copyWith(primary: accent, onPrimary: Colors.white, surface: const Color(0xFF121417));
  return ThemeData(
    colorScheme: scheme,
    useMaterial3: true,
    scaffoldBackgroundColor: const Color(0xFF0C0D0F),
    materialTapTargetSize: MaterialTapTargetSize.padded,
    visualDensity: VisualDensity.standard,
    cardTheme: const CardThemeData(color: Color(0xFF1A1D21), margin: EdgeInsets.symmetric(vertical: 4)),
    appBarTheme: const AppBarTheme(backgroundColor: Color(0xFF0C0D0F), centerTitle: false),
    floatingActionButtonTheme:
        const FloatingActionButtonThemeData(backgroundColor: accent, foregroundColor: Colors.white),
  );
}

class TrackTimerApp extends StatelessWidget {
  const TrackTimerApp({super.key, required this.api});
  final Api api;

  @override
  Widget build(BuildContext context) => ApiScope(
        api: api,
        child: MaterialApp(
          title: 'Track Timer',
          debugShowCheckedModeBanner: false,
          theme: buildTheme(),
          home: Root(api: api),
        ),
      );
}

/// Shows the login screen until a session exists; any 401 later bounces back here.
class Root extends StatefulWidget {
  const Root({super.key, required this.api});
  final Api api;
  @override
  State<Root> createState() => _RootState();
}

class _RootState extends State<Root> {
  Object? _checkError;

  @override
  void initState() {
    super.initState();
    widget.api.session.addListener(_onSession);
    if (widget.api.session.value == null) _check();
  }

  @override
  void dispose() {
    widget.api.session.removeListener(_onSession);
    super.dispose();
  }

  void _onSession() {
    if (!mounted) return;
    if (widget.api.session.value == false) {
      // Drop any pushed pages (ride view etc.) and show login.
      Navigator.of(context).popUntil((r) => r.isFirst);
    }
    setState(() {});
  }

  Future<void> _check() async {
    setState(() => _checkError = null);
    try {
      await widget.api.settings();
      widget.api.session.value = true;
    } on UnauthorizedException {
      widget.api.session.value = false;
    } catch (e) {
      if (mounted) setState(() => _checkError = e);
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = widget.api.session.value;
    if (s == null) {
      return Scaffold(
        body: _checkError != null
            ? ErrorView(_checkError!, onRetry: _check)
            : const Center(child: CircularProgressIndicator()),
      );
    }
    if (s == false) return const LoginScreen();
    return const HomeShell();
  }
}

class HomeShell extends StatefulWidget {
  const HomeShell({super.key});
  @override
  State<HomeShell> createState() => _HomeShellState();
}

class _HomeShellState extends State<HomeShell> {
  int _tab = 0;
  // Bumped on every tab switch so lists refresh when you come back to them.
  final _visits = [0, 0, 0, 0];

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: IndexedStack(index: _tab, children: [
        RidesScreen(key: ValueKey('rides${_visits[0]}')),
        RidersScreen(key: ValueKey('riders${_visits[1]}')),
        TracksScreen(key: ValueKey('tracks${_visits[2]}')),
        SettingsScreen(key: ValueKey('settings${_visits[3]}')),
      ]),
      bottomNavigationBar: NavigationBar(
        selectedIndex: _tab,
        onDestinationSelected: (i) => setState(() {
          if (i != _tab) _visits[i]++;
          _tab = i;
        }),
        destinations: const [
          NavigationDestination(icon: Icon(Icons.flag_outlined), selectedIcon: Icon(Icons.flag), label: 'Rides'),
          NavigationDestination(icon: Icon(Icons.people_outline), selectedIcon: Icon(Icons.people), label: 'Riders'),
          NavigationDestination(icon: Icon(Icons.route_outlined), selectedIcon: Icon(Icons.route), label: 'Tracks'),
          NavigationDestination(
              icon: Icon(Icons.settings_outlined), selectedIcon: Icon(Icons.settings), label: 'Settings'),
        ],
      ),
    );
  }
}
