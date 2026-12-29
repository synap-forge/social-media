"""The categories of a city post. The order is the model's output order: change it only before training."""

CATEGORIES = [
    ("city", "City hall and services"),
    ("politics", "Politics"),
    ("transport", "Transport"),
    ("safety", "Safety"),
    ("weather", "Weather"),
    ("events", "Events"),
    ("sport", "Sport"),
    ("culture", "Food and culture"),
    ("housing", "Housing and costs, jobs and pay"),
    ("adverts", "Adverts and shopping"),
    ("technology", "Technology and science"),
    ("finance", "Finance: banks, markets, money"),
    ("economy", "Economy: prices, trade"),
    ("business", "Business: companies and deals"),
    ("travel", "Travel and places"),
    ("personal", "Personal posts and chat"),
    ("community", "Community: charity, neighbours, pets"),
    ("health", "Health"),
    ("education", "Education"),
    ("other", "Other: bots, games, history, unclear"),
]
NAMES = [name for name, _ in CATEGORIES]
