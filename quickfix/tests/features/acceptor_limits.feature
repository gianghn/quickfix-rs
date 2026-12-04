Feature: A broker port limits the connections that have not logged on

  The trade gateway can cap the connections open at once on a broker port, and give a new
  connection a few seconds to log on, so a host that reaches the port cannot exhaust the gateway.

  Rule: A connection beyond the port's cap is closed, and the brokers already on stay

    Scenario: Stranger beyond the cap is turned away
      Given a broker port that takes one connection, held by the logged-on broker
      When a stranger connects
      Then the stranger's connection is closed
      And the broker's session stays logged on

  Rule: A connection that has not logged on within the port's logon time is closed

    Scenario: Silent stranger is closed at the logon time
      Given a broker port that gives a connection one second to log on
      When a stranger connects and sends nothing
      Then the stranger's connection is closed

  Rule: A limit that is not a whole number of at least one stops the engine at start-up

    Scenario Outline: Zero limit stops the engine
      Given a broker port whose <limit> is zero
      When the engine starts
      Then it stops with a configuration error that names the <limit> setting

      Examples:
        | description         | limit          |
        | No connections      | connection cap |
        | No time to log on   | logon time     |
